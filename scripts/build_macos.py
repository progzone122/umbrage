#!/usr/bin/env python3
"""Package Umbrage as a self-contained macOS ARM64 .app bundle and .dmg.

Pipeline:
  1. Locate Qt6 (qmake, rcc, macdeployqt) and macOS packaging tools.
  2. Optionally run unit tests (--test).
  3. Rebuild qtbridge-runtime against the active Qt and cargo build --release.
  4. Generate Umbrage.icns from src/ui/Assets/umbrage-icon.svg.
  5. Assemble dist/Umbrage.app and run macdeployqt with a QML import stub so
     Qt frameworks, plugins, and QML modules are bundled inside the app.
  6. Strip host/Homebrew rpaths and verify every Mach-O inside Umbrage.app
     only references bundle-relative or Apple system libraries.
  7. Ad-hoc sign Umbrage.app (required on Apple Silicon after Mach-O edits).
  8. Optionally run an isolated offscreen smoke test (--smoke-test).
  9. Create dist/Umbrage-<version>-macos-arm64.dmg with an Applications link.

Run from anywhere:  python3 scripts/build_macos.py --smoke-test
"""

from __future__ import annotations

import argparse
import os
import platform
import shutil
import signal
import subprocess
import sys
import tempfile
import textwrap
from pathlib import Path

from _app_meta import read_app_version

PROJECT_ROOT = Path(__file__).resolve().parent.parent
TARGET = "aarch64-apple-darwin"
APP_NAME = "Umbrage"
APP_VERSION = read_app_version()
CACHE_DIR = Path.home() / ".cache" / "umbrage-cross"
DIST_DIR = PROJECT_ROOT / "dist"
APP_BUNDLE = DIST_DIR / f"{APP_NAME}.app"
ICON_SRC = PROJECT_ROOT / "src" / "ui" / "Assets" / "umbrage-icon.svg"

QML_STUB = """\
import QtQuick
import QtQuick.Window
import QtQuick.Controls
import QtQuick.Controls.Basic
import QtQuick.Controls.Fusion
import QtQuick.Controls.impl
import QtQuick.Layouts
import Qt.labs.platform
Item {}
"""

INFO_PLIST_TEMPLATE = """\
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>{app_name}</string>
    <key>CFBundleDisplayName</key>
    <string>{app_name}</string>
    <key>CFBundleIdentifier</key>
    <string>org.umbrage.app</string>
    <key>CFBundleVersion</key>
    <string>{app_version}</string>
    <key>CFBundleShortVersionString</key>
    <string>{app_version}</string>
    <key>CFBundleExecutable</key>
    <string>umbrage</string>
    <key>CFBundleIconFile</key>
    <string>{app_name}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
"""

SMOKE_ERROR_NEEDLES = (
    "failed to load component",
    "is not installed",
    "Logic error:",
    "QQmlApplicationEngine failed",
    "Library not loaded",
    "Cannot load library",
    "Could not find the Qt platform plugin",
)


def log(msg: str) -> None:
    print(f"\033[1;36m==>\033[0m {msg}", flush=True)


def die(msg: str) -> None:
    print(f"\033[1;31merror:\033[0m {msg}", file=sys.stderr)
    sys.exit(1)


def run(cmd: list[str], **kwargs) -> None:
    print("   $ " + " ".join(str(c) for c in cmd), flush=True)
    subprocess.run(cmd, check=True, **kwargs)


def capture(cmd: list[str], **kwargs) -> str:
    out = subprocess.run(cmd, check=True, capture_output=True, text=True, **kwargs)
    return out.stdout


def ensure_system_tools() -> None:
    for tool in (
        "cargo",
        "codesign",
        "hdiutil",
        "iconutil",
        "install_name_tool",
        "otool",
        "sips",
    ):
        if shutil.which(tool) is None:
            die(f"{tool} not found on PATH")


def find_qt6_qmake() -> Path:
    candidates: list[Path] = []
    if env_qmake := os.environ.get("QMAKE"):
        candidates.append(Path(env_qmake))
    for var in ("QT_ROOT_DIR", "QTDIR", "QT_DIR", "QT6_DIR"):
        if root := os.environ.get(var):
            candidates.append(Path(root) / "bin" / "qmake")
    for name in ("qmake6", "qmake"):
        if found := shutil.which(name):
            candidates.append(Path(found))
    candidates.extend(
        [
            Path("/opt/homebrew/opt/qt/bin/qmake"),
            Path("/usr/local/opt/qt/bin/qmake"),
        ]
    )

    for candidate in candidates:
        if not candidate.exists():
            continue
        out = subprocess.run(
            [str(candidate), "-query", "QT_VERSION"], capture_output=True, text=True
        )
        if out.returncode == 0 and out.stdout.strip().startswith("6."):
            return candidate

    die("Qt6 qmake not found. Set QMAKE or QT_ROOT_DIR, or install Qt6.")


def qt_query(qmake: Path, var: str) -> str:
    return capture([str(qmake), "-query", var]).strip()


def find_rcc(qmake: Path) -> Path:
    if env_rcc := os.environ.get("RCC"):
        p = Path(env_rcc)
        if p.exists():
            return p
    for var in ("QT_INSTALL_LIBEXECS", "QT_INSTALL_BINS"):
        candidate = Path(qt_query(qmake, var)) / "rcc"
        if candidate.exists():
            return candidate
    if found := shutil.which("rcc"):
        return Path(found)
    die("rcc not found for the active Qt6 installation")


def find_macdeployqt(qmake: Path) -> Path:
    candidate = Path(qt_query(qmake, "QT_INSTALL_BINS")) / "macdeployqt"
    if candidate.exists():
        return candidate
    if found := shutil.which("macdeployqt"):
        return Path(found)
    die("macdeployqt not found for the active Qt6 installation")


def build_env(qmake: Path, rcc: Path) -> dict[str, str]:
    env = os.environ.copy()
    env["QMAKE"] = str(qmake)
    env["RCC"] = str(rcc)
    return env


def cargo_test(env: dict[str, str]) -> None:
    log("Running Rust unit and integration tests")
    run(["cargo", "test", "--lib", "--tests"], cwd=PROJECT_ROOT, env=env)


def cargo_build(env: dict[str, str], clean: bool) -> Path:
    if clean:
        log(f"cargo clean (release, {TARGET})")
        run(["cargo", "clean", "--release", "--target", TARGET], cwd=PROJECT_ROOT)
    else:
        # qtbridge-runtime compiles C++ against private Qt headers
        # (QMetaObjectBuilder) whose ABI changes between Qt minor versions,
        # and its build.rs does not track the Qt version. Always rebuild it.
        run(
            [
                "cargo",
                "clean",
                "--release",
                "--target",
                TARGET,
                "-p",
                "qtbridge-runtime",
            ],
            cwd=PROJECT_ROOT,
        )

    log(f"Building release binary ({TARGET})")
    run(
        ["cargo", "build", "--release", "--target", TARGET],
        cwd=PROJECT_ROOT,
        env=env,
    )

    exe = PROJECT_ROOT / "target" / TARGET / "release" / "umbrage"
    if not exe.exists():
        die(f"build did not produce {exe}")
    log(f"Built {exe}")
    return exe


def build_icns(dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="umbrage-icon-") as tmp:
        tmp_dir = Path(tmp)
        png_1024 = tmp_dir / "icon_1024.png"

        rsvg = shutil.which("rsvg-convert")
        if rsvg:
            run(
                [rsvg, "-w", "1024", "-h", "1024", str(ICON_SRC), "-o", str(png_1024)]
            )
        elif qlmanage := shutil.which("qlmanage"):
            run([qlmanage, "-t", "-s", "1024", "-o", str(tmp_dir), str(ICON_SRC)])
            rendered = tmp_dir / f"{ICON_SRC.name}.png"
            if not rendered.exists():
                die(f"qlmanage did not render {rendered}")
            rendered.rename(png_1024)
        else:
            die("neither rsvg-convert nor qlmanage found to render Umbrage.icns")

        iconset = tmp_dir / f"{APP_NAME}.iconset"
        iconset.mkdir()
        sizes = (
            ("icon_16x16.png", 16),
            ("icon_16x16@2x.png", 32),
            ("icon_32x32.png", 32),
            ("icon_32x32@2x.png", 64),
            ("icon_128x128.png", 128),
            ("icon_128x128@2x.png", 256),
            ("icon_256x256.png", 256),
            ("icon_256x256@2x.png", 512),
            ("icon_512x512.png", 512),
            ("icon_512x512@2x.png", 1024),
        )
        for name, px in sizes:
            run(
                [
                    "sips",
                    "-z",
                    str(px),
                    str(px),
                    str(png_1024),
                    "--out",
                    str(iconset / name),
                ],
                stdout=subprocess.DEVNULL,
            )

        run(["iconutil", "-c", "icns", str(iconset), "-o", str(dest)])
    log(f"Generated icon: {dest}")


def assemble_app(exe: Path) -> Path:
    if APP_BUNDLE.exists():
        shutil.rmtree(APP_BUNDLE)
    (APP_BUNDLE / "Contents" / "MacOS").mkdir(parents=True)
    (APP_BUNDLE / "Contents" / "Resources").mkdir(parents=True)

    log(f"Assembling app bundle: {APP_BUNDLE}")
    app_exe = APP_BUNDLE / "Contents" / "MacOS" / "umbrage"
    shutil.copy2(exe, app_exe)
    app_exe.chmod(0o755)

    (APP_BUNDLE / "Contents" / "Info.plist").write_text(
        INFO_PLIST_TEMPLATE.format(app_name=APP_NAME, app_version=APP_VERSION),
        encoding="utf-8",
    )

    build_icns(APP_BUNDLE / "Contents" / "Resources" / f"{APP_NAME}.icns")
    return app_exe


def deploy_qt(qmake: Path, macdeployqt: Path) -> None:
    stub_dir = CACHE_DIR / "qml-stub-macos"
    stub_dir.mkdir(parents=True, exist_ok=True)
    (stub_dir / "stub.qml").write_text(QML_STUB, encoding="utf-8")

    qt_libs = Path(qt_query(qmake, "QT_INSTALL_LIBS"))
    qt_plugins = Path(qt_query(qmake, "QT_INSTALL_PLUGINS"))
    qt_qml = Path(qt_query(qmake, "QT_INSTALL_QML"))

    # Pre-stage plugins that macdeployqt doesn't always copy automatically:
    # - libqoffscreen.dylib: needed for headless CI smoke tests
    # - libqsvgicon.dylib / libqsvg.dylib: needed for SVG window/UI icons
    extra_executables: list[Path] = []
    for rel in (
        "platforms/libqoffscreen.dylib",
        "iconengines/libqsvgicon.dylib",
        "imageformats/libqsvg.dylib",
    ):
        src = qt_plugins / rel
        if src.exists():
            dest = APP_BUNDLE / "Contents" / "PlugIns" / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dest)
            extra_executables.append(dest)

    cmd = [
        str(macdeployqt),
        str(APP_BUNDLE),
        f"-qmldir={stub_dir}",
        f"-libpath={qt_libs}",
        "-appstore-compliant",
        "-no-codesign",
        "-verbose=1",
    ]
    for extra in extra_executables:
        cmd.append(f"-executable={extra}")

    log("Deploying Qt frameworks, plugins, and QML modules with macdeployqt")
    run(cmd, cwd=PROJECT_ROOT)

    # Official Qt macOS kits ship external DB driver plugins (qsqlmimer,
    # qsqlodbc, qsqlpsql, etc.) linked against third-party client libraries
    # that are absent on build hosts and unused by Umbrage. Keep only SQLite,
    # which links Apple's /usr/lib/libsqlite3.dylib.
    sqldrivers_dir = APP_BUNDLE / "Contents" / "PlugIns" / "sqldrivers"
    if sqldrivers_dir.is_dir():
        removed_sql: list[str] = []
        for dylib in sorted(sqldrivers_dir.glob("*.dylib")):
            if dylib.name != "libqsqlite.dylib":
                dylib.unlink()
                removed_sql.append(dylib.name)
        if removed_sql:
            log(f"Removed unused external SQL driver plugins: {removed_sql}")

    # Guarantee qt.conf and required QML style modules exist.
    qt_conf = APP_BUNDLE / "Contents" / "Resources" / "qt.conf"
    if not qt_conf.exists():
        qt_conf.write_text(
            textwrap.dedent(
                """\
                [Paths]
                Plugins = PlugIns
                Imports = Resources/qml
                Qml2Imports = Resources/qml
                """
            ),
            encoding="utf-8",
        )

    qml_dest = APP_BUNDLE / "Contents" / "Resources" / "qml"
    for rel in (
        "QtQuick/Controls/Basic",
        "QtQuick/Controls/Fusion",
        "QtQuick/Controls/impl",
    ):
        dest = qml_dest / rel
        if dest.is_dir():
            continue
        src = qt_qml / rel
        if not src.is_dir():
            die(f"required QML module not found in Qt installation: {src}")
        log(f"Copying missing QML module: {rel}")
        shutil.copytree(src, dest, dirs_exist_ok=True)


def list_rpaths(macho: Path) -> list[str]:
    out = capture(["otool", "-l", str(macho)])
    rpaths: list[str] = []
    lines = out.splitlines()
    for i, line in enumerate(lines):
        if "cmd LC_RPATH" in line:
            for follow in lines[i + 1 : i + 5]:
                stripped = follow.strip()
                if stripped.startswith("path "):
                    rpaths.append(stripped[len("path ") :].split(" (offset")[0])
                    break
    return rpaths


def sanitize_rpaths(app_exe: Path) -> None:
    """Remove all non-bundle LC_RPATH entries so dyld can never load a
    mismatched host/Homebrew Qt instead of the bundled frameworks.
    """
    rpaths = list_rpaths(app_exe)
    removed: list[str] = []
    for rp in rpaths:
        if not rp.startswith(("@executable_path", "@loader_path")):
            run(["install_name_tool", "-delete_rpath", rp, str(app_exe)])
            removed.append(rp)

    remaining = list_rpaths(app_exe)
    bundle_rpath = "@executable_path/../Frameworks"
    if bundle_rpath not in remaining:
        run(["install_name_tool", "-add_rpath", bundle_rpath, str(app_exe)])

    log(f"Sanitized LC_RPATH on {app_exe.name} (removed: {removed or 'none'})")


def is_macho(path: Path) -> bool:
    if path.is_symlink() or not path.is_file():
        return False
    try:
        with path.open("rb") as f:
            magic = f.read(4)
    except OSError:
        return False
    return magic in (
        b"\xcf\xfa\xed\xfe",  # MH_MAGIC_64
        b"\xfe\xed\xfa\xcf",  # MH_CIGAM_64
        b"\xca\xfe\xba\xbe",  # FAT_MAGIC
        b"\xbe\xba\xfe\xca",  # FAT_CIGAM
        b"\xca\xfe\xba\xbf",  # FAT_MAGIC_64
        b"\xbf\xba\xfe\xca",  # FAT_CIGAM_64
    )


def is_otool_header(line: str, path: Path) -> bool:
    s = str(path)
    return line == f"{s}:" or (
        line.startswith(f"{s} (architecture ") and line.endswith(":")
    )


def otool_install_names(path: Path) -> set[str]:
    """Return LC_ID_DYLIB install names across all Mach-O slices."""
    names: set[str] = set()
    for line in capture(["otool", "-D", str(path)]).splitlines():
        if not line or is_otool_header(line, path):
            continue
        stripped = line.strip()
        if stripped:
            names.add(stripped)
    return names


def otool_linked_libs(path: Path) -> list[str]:
    """Return deduplicated external library references across all Mach-O slices,
    skipping section headers (including universal/fat architecture headers) and
    each slice's own LC_ID_DYLIB install name.
    """
    self_ids = otool_install_names(path)
    deps: list[str] = []
    seen: set[str] = set()
    slice_idx = 0
    for line in capture(["otool", "-L", str(path)]).splitlines():
        if not line:
            continue
        if is_otool_header(line, path) or not line[0].isspace():
            slice_idx = 0
            continue
        dep = line.strip().split(" (compatibility version")[0]
        if dep and not (slice_idx == 0 and dep in self_ids) and dep not in seen:
            seen.add(dep)
            deps.append(dep)
        slice_idx += 1
    return deps


def verify_bundle_links(app_exe: Path) -> None:
    log("Verifying Mach-O library references and RPATHs across Umbrage.app")

    rpaths = list_rpaths(app_exe)
    bad_rpaths = [
        rp for rp in rpaths if not rp.startswith(("@executable_path", "@loader_path"))
    ]
    if bad_rpaths:
        die(f"{app_exe} still contains host LC_RPATH entries: {bad_rpaths}")

    allowed_prefixes = (
        "@rpath/",
        "@executable_path/",
        "@loader_path/",
        "/System/Library/",
        "/usr/lib/",
    )

    bad_links: list[str] = []
    checked = 0
    for path in sorted(APP_BUNDLE.rglob("*")):
        if not is_macho(path):
            continue
        checked += 1
        for dep in otool_linked_libs(path):
            if not dep.startswith(allowed_prefixes):
                rel = path.relative_to(APP_BUNDLE)
                bad_links.append(f"  {rel} -> {dep}")

    if bad_links:
        die(
            "Umbrage.app contains non-portable library references:\n"
            + "\n".join(bad_links[:40])
        )
    log(f"Verified {checked} Mach-O binaries: zero external Qt/Homebrew references")


def codesign_bundle() -> None:
    log("Ad-hoc code signing Umbrage.app")
    run(["codesign", "--force", "--deep", "--sign", "-", str(APP_BUNDLE)])
    run(
        [
            "codesign",
            "--verify",
            "--deep",
            "--strict",
            "--verbose=2",
            str(APP_BUNDLE),
        ]
    )


def smoke_test(app_exe: Path) -> None:
    # Strip every Qt/dyld override so the test proves Umbrage.app works with
    # only its bundled frameworks, plugins, and QML modules.
    env = {
        k: v
        for k, v in os.environ.items()
        if k
        not in (
            "QMAKE",
            "RCC",
            "QT_ROOT_DIR",
            "QTDIR",
            "QT_DIR",
            "QT6_DIR",
            "QT_PLUGIN_PATH",
            "QML_IMPORT_PATH",
            "QML2_IMPORT_PATH",
            "DYLD_LIBRARY_PATH",
            "DYLD_FRAMEWORK_PATH",
            "DYLD_FALLBACK_LIBRARY_PATH",
            "DYLD_FALLBACK_FRAMEWORK_PATH",
        )
    }
    env["QT_QPA_PLATFORM"] = "offscreen"

    log("Smoke test: launching Umbrage.app with QT_QPA_PLATFORM=offscreen for 15s")
    proc = subprocess.Popen(
        [str(app_exe)],
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
    )
    timed_out = False
    try:
        stdout, stderr = proc.communicate(timeout=15)
    except subprocess.TimeoutExpired:
        timed_out = True
        try:
            os.killpg(proc.pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        try:
            stdout, stderr = proc.communicate(timeout=5)
        except subprocess.TimeoutExpired:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            stdout, stderr = proc.communicate()

    output = (stdout or "") + (stderr or "")
    for needle in SMOKE_ERROR_NEEDLES:
        if needle in output:
            die(f"smoke test failed: {needle!r} found in output:\n{output[-2000:]}")

    if timed_out:
        log("Smoke test passed: app stayed alive for 15s without Qt/QML errors")
    elif proc.returncode == 0:
        log("Smoke test finished: app exited cleanly")
    else:
        die(
            f"app crashed during smoke test (exit code {proc.returncode}):\n{output[-2000:]}"
        )


def build_dmg() -> Path:
    DIST_DIR.mkdir(parents=True, exist_ok=True)
    dmg = DIST_DIR / f"{APP_NAME}-{APP_VERSION}-macos-arm64.dmg"
    if dmg.exists():
        dmg.unlink()

    with tempfile.TemporaryDirectory(prefix="umbrage-dmg-") as tmp:
        staging = Path(tmp) / APP_NAME
        staging.mkdir()
        shutil.copytree(APP_BUNDLE, staging / APP_BUNDLE.name, symlinks=True)
        (staging / "Applications").symlink_to("/Applications")

        log(f"Creating DMG: {dmg}")
        run(
            [
                "hdiutil",
                "create",
                "-volname",
                f"{APP_NAME} {APP_VERSION}",
                "-srcfolder",
                str(staging),
                "-ov",
                "-format",
                "UDZO",
                str(dmg),
            ]
        )

    if not dmg.exists() or dmg.stat().st_size == 0:
        die(f"hdiutil did not produce a valid DMG at {dmg}")
    log(f"DMG ready: {dmg} ({dmg.stat().st_size / (1024 * 1024):.1f} MiB)")
    return dmg


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Build Umbrage as a self-contained macOS ARM64 .app and .dmg"
    )
    parser.add_argument("--clean", action="store_true")
    parser.add_argument("--test", action="store_true")
    parser.add_argument("--no-dmg", action="store_true")
    parser.add_argument("--smoke-test", action="store_true")
    args = parser.parse_args()

    if platform.system() != "Darwin":
        die(f"build_macos.py must run on macOS (got {platform.system()})")
    if platform.machine() != "arm64":
        die(f"unsupported architecture: {platform.machine()} (expected arm64)")

    ensure_system_tools()
    qmake = find_qt6_qmake()
    rcc = find_rcc(qmake)
    macdeployqt = find_macdeployqt(qmake)
    log(
        f"Using Qt {qt_query(qmake, 'QT_VERSION')} "
        f"(qmake={qmake}, rcc={rcc}, macdeployqt={macdeployqt})"
    )

    env = build_env(qmake, rcc)
    if args.test:
        cargo_test(env)

    exe = cargo_build(env, args.clean)
    app_exe = assemble_app(exe)
    deploy_qt(qmake, macdeployqt)
    sanitize_rpaths(app_exe)
    verify_bundle_links(app_exe)
    codesign_bundle()

    if args.smoke_test:
        smoke_test(app_exe)

    if args.no_dmg:
        log(f"App bundle ready: {APP_BUNDLE}")
        return 0

    build_dmg()
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except subprocess.CalledProcessError as exc:
        die(f"command failed ({exc.returncode}): {exc.cmd}")
