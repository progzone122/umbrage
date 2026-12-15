use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use umbrage::templates::export::{
    ExportFile, ExportFiles, ExportPayload, ExportVersion, FirmwareFileKind, build_yaml,
    classify_firmware_bytes, classify_template_files, import_template_file, parse_yaml,
};

/// Writes `content` to a unique temp file and returns its path. The basename
/// is what ends up in the YAML, so the directory can be anything.
fn temp_file(name: &str, content: &[u8]) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "umbrage-export-test-{}-{id}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

#[test]
fn exports_yaml_with_computed_checksums() {
    let da = temp_file("MT6769_USER.bin", b"da-content");
    let auth = temp_file("auth.bin", b"auth-content");
    let preloader = temp_file("preloader.bin", b"preloader-content");

    let payload = ExportPayload {
        vendor: "Motorola".into(),
        model: "G13/G23".into(),
        codename: "penangf".into(),
        versions: vec![
            ExportVersion {
                default: true,
                name: "Carbonara Exploit or Unlocked BL".into(),
                description:
                    "Works with an unlocked bootloader. Vulnerable to the Carbonara exploit.".into(),
                files: ExportFiles {
                    da: ExportFile::Path(da.to_string_lossy().into_owned()),
                    auth: ExportFile::Path(auth.to_string_lossy().into_owned()),
                    preloader: ExportFile::Path(String::new()),
                },
            },
            ExportVersion {
                default: false,
                name: "Official Signed Flashing (Locked BL)".into(),
                description:
                    "Works on a locked bootloader via a flash tool. The flashing is highly limited."
                        .into(),
                files: ExportFiles {
                    da: ExportFile::Path(String::new()),
                    auth: ExportFile::Path(String::new()),
                    preloader: ExportFile::Path(preloader.to_string_lossy().into_owned()),
                },
            },
        ],
    };

    let yaml = build_yaml(&payload).unwrap();

    assert_eq!(
        yaml,
        r#"vendor: Motorola
model: G13/G23
codename: penangf
versions:
  - id: 0
    default: true
    name: "Carbonara Exploit or Unlocked BL"
    description: "Works with an unlocked bootloader. Vulnerable to the Carbonara exploit."
    files:
      da: MT6769_USER.bin
      auth: auth.bin
    checksums:
      da: 6c4aca13a53829ae3108519acd450cdbdfa808ed06e3d7f1b59354969413bffb
      auth: b6799d5531c2cd10f4b5ccdd5a953c2d6c5f52915a561cd16a0a0c38cce3e174
  - id: 1
    name: "Official Signed Flashing (Locked BL)"
    description: "Works on a locked bootloader via a flash tool. The flashing is highly limited."
    files:
      preloader: preloader.bin
    checksums:
      preloader: 4a492fadef86732b7736311ceaa067a0ca159ea3ba520719a603fad8ec623b4c
"#
    );
}

#[test]
fn exports_named_files_without_reading_disk() {
    let payload = ExportPayload {
        vendor: "Motorola".into(),
        model: "G13/G23".into(),
        codename: "penangf".into(),
        versions: vec![ExportVersion {
            default: true,
            name: "Carbonara Exploit or Unlocked BL".into(),
            description: "Works with an unlocked bootloader.".into(),
            files: ExportFiles {
                da: ExportFile::Named {
                    name: "MT6769_USER.bin".into(),
                    sha256: "5fce44cc54451997159d3fd78564d1ddafdfda02341fedcadeee8780004258a9"
                        .into(),
                },
                auth: ExportFile::Path(String::new()),
                preloader: ExportFile::Path(String::new()),
            },
        }],
    };

    let yaml = build_yaml(&payload).unwrap();

    assert_eq!(
        yaml,
        r#"vendor: Motorola
model: G13/G23
codename: penangf
versions:
  - id: 0
    default: true
    name: "Carbonara Exploit or Unlocked BL"
    description: "Works with an unlocked bootloader."
    files:
      da: MT6769_USER.bin
    checksums:
      da: 5fce44cc54451997159d3fd78564d1ddafdfda02341fedcadeee8780004258a9
"#
    );
}

#[test]
fn quotes_unsafe_scalars() {
    let payload = ExportPayload {
        vendor: "Tecno".into(),
        model: "Pova 4".into(),
        codename: "pova".into(),
        versions: vec![ExportVersion {
            default: false,
            name: "He said \"hi\"".into(),
            description: "Contains # a hash".into(),
            files: ExportFiles::default(),
        }],
    };

    let yaml = build_yaml(&payload).unwrap();

    assert!(yaml.contains("model: \"Pova 4\""));
    assert!(yaml.contains(r#"name: "He said \"hi\"""#));
    assert!(yaml.contains("description: \"Contains # a hash\""));
}

#[test]
fn roundtrips_exported_yaml_via_parse_yaml() {
    let da = temp_file("MT6769_USER.bin", b"da-content");
    let auth = temp_file("auth.bin", b"auth-content");

    let payload = ExportPayload {
        vendor: "Tecno".into(),
        model: "Pova 4".into(),
        codename: "pova".into(),
        versions: vec![ExportVersion {
            default: true,
            name: "He said \"hi\"".into(),
            description: "Contains # a hash".into(),
            files: ExportFiles {
                da: ExportFile::Path(da.to_string_lossy().into_owned()),
                auth: ExportFile::Path(auth.to_string_lossy().into_owned()),
                preloader: ExportFile::Path(String::new()),
            },
        }],
    };

    let yaml = build_yaml(&payload).unwrap();
    let imported = parse_yaml(&yaml).unwrap();

    assert_eq!(imported.vendor, "Tecno");
    assert_eq!(imported.model, "Pova 4");
    assert_eq!(imported.codename, "pova");
    assert_eq!(imported.versions.len(), 1);
    let v = &imported.versions[0];
    assert!(v.default);
    assert_eq!(v.name, "He said \"hi\"");
    assert_eq!(v.description, "Contains # a hash");
    assert_eq!(v.da.name, "MT6769_USER.bin");
    assert_eq!(
        v.da.sha256,
        "6c4aca13a53829ae3108519acd450cdbdfa808ed06e3d7f1b59354969413bffb"
    );
    assert_eq!(v.auth.name, "auth.bin");
    assert!(v.preloader.name.is_empty());
}

#[test]
fn rejects_non_template_yaml() {
    let err = parse_yaml("general: MTK_PLATFORM_CFG\ninfo:\n  - config_version: V1.1.2\n");
    assert!(err.is_err());
}

#[test]
fn import_template_file_resolves_sibling_when_checksum_missing() {
    let dir = std::env::temp_dir().join(format!("umbrage-import-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let da_path = dir.join("MTK_AllInOne_DA.bin");
    std::fs::write(&da_path, b"dummy").unwrap();
    let yml_path = dir.join("meta.yml");
    std::fs::write(
        &yml_path,
        "vendor: Xiaomi\nmodel: Redmi\ncodename: begonia\nversions:\n  - id: 0\n    name: Stock\n    files:\n      da: MTK_AllInOne_DA.bin\n",
    )
    .unwrap();

    let imported = import_template_file(yml_path.to_str().unwrap()).unwrap();
    assert_eq!(imported.codename, "begonia");
    assert_eq!(imported.versions[0].da.path, da_path.to_string_lossy());
    assert!(imported.versions[0].da.name.is_empty());
}

#[test]
fn classifies_firmware_files_by_filename_fallback() {
    assert_eq!(
        classify_firmware_bytes(b"random", "MTK_AllInOne_DA.bin"),
        Some(FirmwareFileKind::Da)
    );
    assert_eq!(
        classify_firmware_bytes(b"random", "auth_sv5.auth"),
        Some(FirmwareFileKind::Auth)
    );
    assert_eq!(
        classify_firmware_bytes(b"random", "preloader_penangf.bin"),
        Some(FirmwareFileKind::Preloader)
    );
    assert_eq!(classify_firmware_bytes(b"random", "notes.txt"), None);

    let da = temp_file("MTK_AllInOne_DA.bin", b"da");
    let auth = temp_file("auth_sv5.auth", b"auth");
    let pl = temp_file("preloader_test.bin", b"pl");
    let other = temp_file("readme.txt", b"hi");

    let res = classify_template_files(&[
        da.to_string_lossy().into_owned(),
        auth.to_string_lossy().into_owned(),
        pl.to_string_lossy().into_owned(),
        other.to_string_lossy().into_owned(),
    ]);
    assert_eq!(res.da, da.to_string_lossy());
    assert_eq!(res.auth, auth.to_string_lossy());
    assert_eq!(res.preloader, pl.to_string_lossy());
    assert_eq!(res.unrecognized, vec!["readme.txt"]);
}
