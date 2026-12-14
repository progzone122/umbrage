use std::path::Path;

use penumbra_mtk::hacc::gfh::{GfhFile, GfhFileType};
use penumbra_mtk::hacc::{Da, Preloader, TryRead};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Payload passed from QML for `exportTemplate`.
#[derive(Debug, Default, Deserialize)]
pub struct ExportPayload {
    pub vendor: String,
    pub model: String,
    pub codename: String,
    #[serde(default)]
    pub versions: Vec<ExportVersion>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ExportVersion {
    #[serde(default)]
    pub default: bool,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub files: ExportFiles,
}

/// File picks for one version. Empty means the slot is unused.
#[derive(Debug, Default, Deserialize)]
pub struct ExportFiles {
    #[serde(default)]
    pub da: ExportFile,
    #[serde(default)]
    pub auth: ExportFile,
    #[serde(default)]
    pub preloader: ExportFile,
}

/// One file for a version. A path has its checksum computed from disk; a named
/// entry carries a checksum straight from the repository.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum ExportFile {
    Path(String),
    Named { name: String, sha256: String },
}

impl Default for ExportFile {
    fn default() -> Self {
        ExportFile::Path(String::new())
    }
}

/// A file name plus its SHA-256, read from disk or carried from the repo.
struct ResolvedFile {
    name: String,
    sha256: String,
}

/// Resolves a file slot into a name + SHA-256. Empty slots resolve to `None`.
fn resolve_file(file: &ExportFile) -> Result<Option<ResolvedFile>, String> {
    match file {
        ExportFile::Named { name, sha256 } if name.is_empty() && sha256.is_empty() => Ok(None),
        ExportFile::Named { name, sha256 } => Ok(Some(ResolvedFile {
            name: name.clone(),
            sha256: sha256.clone(),
        })),
        ExportFile::Path(value) => {
            let path = crate::file_uri_to_path(value);
            if path.is_empty() {
                return Ok(None);
            }

            let name = Path::new(&path)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();

            let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read {path}: {e}"))?;
            let sha256: String = Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();

            Ok(Some(ResolvedFile { name, sha256 }))
        }
    }
}

/// Builds the meta.yml document for `payload`.
pub fn build_yaml(payload: &ExportPayload) -> Result<String, String> {
    let mut out = String::new();

    out.push_str(&format!("vendor: {}\n", yaml_scalar(&payload.vendor)));
    out.push_str(&format!("model: {}\n", yaml_scalar(&payload.model)));
    out.push_str(&format!("codename: {}\n", yaml_scalar(&payload.codename)));
    out.push_str("versions:\n");

    for (index, version) in payload.versions.iter().enumerate() {
        let da = resolve_file(&version.files.da)?;
        let auth = resolve_file(&version.files.auth)?;
        let preloader = resolve_file(&version.files.preloader)?;

        out.push_str(&format!("  - id: {index}\n"));
        if version.default {
            out.push_str("    default: true\n");
        }
        out.push_str(&format!("    name: {}\n", yaml_scalar(&version.name)));
        out.push_str(&format!(
            "    description: {}\n",
            yaml_scalar(&version.description)
        ));

        out.push_str("    files:\n");
        write_file_entry(&mut out, "da", da.as_ref());
        write_file_entry(&mut out, "auth", auth.as_ref());
        write_file_entry(&mut out, "preloader", preloader.as_ref());

        out.push_str("    checksums:\n");
        write_checksum_entry(&mut out, "da", da.as_ref());
        write_checksum_entry(&mut out, "auth", auth.as_ref());
        write_checksum_entry(&mut out, "preloader", preloader.as_ref());
    }

    Ok(out)
}

fn write_file_entry(out: &mut String, key: &str, file: Option<&ResolvedFile>) {
    if let Some(file) = file {
        out.push_str(&format!("      {key}: {}\n", yaml_scalar(&file.name)));
    }
}

fn write_checksum_entry(out: &mut String, key: &str, file: Option<&ResolvedFile>) {
    if let Some(file) = file {
        out.push_str(&format!("      {key}: {}\n", file.sha256));
    }
}

/// Quotes a scalar when it is not safe as a bare YAML token.
fn yaml_scalar(value: &str) -> String {
    if is_plain_safe(value) {
        value.to_string()
    } else {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

fn is_plain_safe(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }

    let lower = value.to_ascii_lowercase();
    if matches!(lower.as_str(), "true" | "false" | "null" | "~") || value.parse::<f64>().is_ok() {
        return false;
    }

    let first = value.chars().next().unwrap();
    if first.is_whitespace() || "-?:,[]{}#&*!|>'\"%@`".contains(first) {
        return false;
    }

    value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '-'))
}

/// File slot returned to QML after importing a template YAML.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedFileSlot {
    pub path: String,
    pub name: String,
    pub sha256: String,
}

/// One version parsed from a template `meta.yml`, shaped for QML.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedVersion {
    pub name: String,
    pub description: String,
    pub default: bool,
    pub da: ImportedFileSlot,
    pub auth: ImportedFileSlot,
    pub preloader: ImportedFileSlot,
}

/// Full template parsed from a `meta.yml` file.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedTemplate {
    pub vendor: String,
    pub model: String,
    pub codename: String,
    pub versions: Vec<ImportedVersion>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VersionSection {
    Root,
    Files,
    Checksums,
}

/// Parses a `meta.yml` document (as produced by `build_yaml`) into an
/// `ImportedTemplate`.
pub fn parse_yaml(yaml: &str) -> Result<ImportedTemplate, String> {
    let mut template = ImportedTemplate::default();
    let mut in_versions = false;
    let mut current: Option<ImportedVersion> = None;
    let mut section = VersionSection::Root;
    let mut section_indent = 0usize;
    let mut saw_known_key = false;

    let flush = |current: &mut Option<ImportedVersion>, versions: &mut Vec<ImportedVersion>| {
        if let Some(version) = current.take() {
            versions.push(version);
        }
    };

    for (line_no, raw_line) in yaml.lines().enumerate() {
        let trimmed_end = raw_line.trim_end();
        let trimmed = trimmed_end.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let indent = trimmed_end.len() - trimmed.len();

        if indent == 0 {
            flush(&mut current, &mut template.versions);
            in_versions = false;
            section = VersionSection::Root;

            let (key, val) = split_yaml_kv(trimmed)
                .ok_or_else(|| format!("Invalid YAML at line {}", line_no + 1))?;
            match key {
                "vendor" => {
                    template.vendor = parse_yaml_scalar(val)?;
                    saw_known_key = true;
                }
                "model" => {
                    template.model = parse_yaml_scalar(val)?;
                    saw_known_key = true;
                }
                "codename" => {
                    template.codename = parse_yaml_scalar(val)?;
                    saw_known_key = true;
                }
                "versions" => {
                    in_versions = true;
                    saw_known_key = true;
                }
                _ => {}
            }
            continue;
        }

        if !in_versions {
            continue;
        }

        // A list item marker starts a new version entry.
        if let Some(rest) = trimmed.strip_prefix('-')
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            flush(&mut current, &mut template.versions);
            current = Some(ImportedVersion::default());
            section = VersionSection::Root;

            let rest = rest.trim_start();
            if !rest.is_empty() && !rest.starts_with('#') {
                let (key, val) = split_yaml_kv(rest)
                    .ok_or_else(|| format!("Invalid YAML at line {}", line_no + 1))?;
                apply_version_field(
                    current.as_mut().unwrap(),
                    key,
                    val,
                    &mut section,
                    &mut section_indent,
                    indent + 2,
                )?;
            }
            continue;
        }

        let Some(version) = current.as_mut() else {
            return Err(format!(
                "Unexpected indented entry before first version at line {}",
                line_no + 1
            ));
        };

        if section != VersionSection::Root && indent <= section_indent {
            section = VersionSection::Root;
        }

        let (key, val) = split_yaml_kv(trimmed)
            .ok_or_else(|| format!("Invalid YAML at line {}", line_no + 1))?;

        match section {
            VersionSection::Root => {
                apply_version_field(version, key, val, &mut section, &mut section_indent, indent)?;
            }
            VersionSection::Files => {
                let name = parse_yaml_scalar(val)?;
                match key {
                    "da" => version.da.name = name,
                    "auth" => version.auth.name = name,
                    "preloader" => version.preloader.name = name,
                    _ => {}
                }
            }
            VersionSection::Checksums => {
                let sha = parse_yaml_scalar(val)?;
                match key {
                    "da" => version.da.sha256 = sha,
                    "auth" => version.auth.sha256 = sha,
                    "preloader" => version.preloader.sha256 = sha,
                    _ => {}
                }
            }
        }
    }

    flush(&mut current, &mut template.versions);

    if !saw_known_key
        || (template.vendor.is_empty()
            && template.model.is_empty()
            && template.codename.is_empty()
            && template.versions.is_empty())
    {
        return Err("File does not look like an Umbrage template YAML".to_string());
    }

    Ok(template)
}

fn apply_version_field(
    version: &mut ImportedVersion,
    key: &str,
    val: &str,
    section: &mut VersionSection,
    section_indent: &mut usize,
    indent: usize,
) -> Result<(), String> {
    match key {
        "name" => version.name = parse_yaml_scalar(val)?,
        "description" => version.description = parse_yaml_scalar(val)?,
        "default" => {
            let parsed = parse_yaml_scalar(val)?;
            version.default = parsed.eq_ignore_ascii_case("true");
        }
        "files" => {
            *section = VersionSection::Files;
            *section_indent = indent;
        }
        "checksums" => {
            *section = VersionSection::Checksums;
            *section_indent = indent;
        }
        _ => {}
    }
    Ok(())
}

/// Reads a template YAML from disk and resolves any file slot without a
/// checksum against sibling files in the same directory.
pub fn import_template_file(raw_path: &str) -> Result<ImportedTemplate, String> {
    let path_str = crate::file_uri_to_path(raw_path);
    let path = Path::new(&path_str);
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read template file {path_str}: {e}"))?;
    let mut imported = parse_yaml(&content)?;

    if let Some(base_dir) = path.parent() {
        for version in &mut imported.versions {
            resolve_imported_slot(&mut version.da, base_dir);
            resolve_imported_slot(&mut version.auth, base_dir);
            resolve_imported_slot(&mut version.preloader, base_dir);
        }
    }

    Ok(imported)
}

fn resolve_imported_slot(slot: &mut ImportedFileSlot, base_dir: &Path) {
    if slot.name.is_empty() || !slot.sha256.is_empty() {
        return;
    }
    let candidate = base_dir.join(&slot.name);
    if candidate.is_file() {
        slot.path = candidate.to_string_lossy().into_owned();
        slot.name.clear();
    }
}

fn split_yaml_kv(line: &str) -> Option<(&str, &str)> {
    let idx = line.find(':')?;
    let key = line[..idx].trim();
    if key.is_empty() {
        return None;
    }
    let val = line[idx + 1..].trim();
    Some((key, val))
}

fn parse_yaml_scalar(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(String::new());
    }

    if let Some(rest) = trimmed.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => return Err("Unterminated escape in YAML string".to_string()),
                },
                '"' => return Ok(out),
                other => out.push(other),
            }
        }
        return Err("Unterminated double-quoted YAML string".to_string());
    }

    if let Some(rest) = trimmed.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    out.push('\'');
                } else {
                    return Ok(out);
                }
            } else {
                out.push(c);
            }
        }
        return Err("Unterminated single-quoted YAML string".to_string());
    }

    // Plain scalar: strip an inline comment only when `#` follows whitespace.
    let mut end = trimmed.len();
    let bytes = trimmed.as_bytes();
    for i in 1..bytes.len() {
        if bytes[i] == b'#' && bytes[i - 1].is_ascii_whitespace() {
            end = i;
            break;
        }
    }
    Ok(trimmed[..end].trim_end().to_string())
}

/// Kind of firmware file detected from a dropped binary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareFileKind {
    Da,
    Auth,
    Preloader,
}

/// Result of classifying one or more dropped firmware files.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct ClassifiedFiles {
    pub da: String,
    pub auth: String,
    pub preloader: String,
    pub unrecognized: Vec<String>,
}

/// Detects whether `bytes` (and fallback `file_name`) represent a MediaTek DA,
/// Auth, or Preloader file. Binary headers take precedence over the filename.
pub fn classify_firmware_bytes(bytes: &[u8], file_name: &str) -> Option<FirmwareFileKind> {
    if Da::try_read(bytes).is_ok() {
        return Some(FirmwareFileKind::Da);
    }

    // Check raw GFH headers before `Preloader::try_read`, because `Preloader`
    // accepts any GFH file at offset 0 (including ToolAuth).
    if let Ok(gfh) = GfhFile::try_read(bytes) {
        if let Some(kind) = gfh_file_type_kind(gfh.file_info().file_type()) {
            return Some(kind);
        }
    }

    if let Ok(pl) = Preloader::try_read(bytes) {
        if let Some(kind) = gfh_file_type_kind(pl.gfh().file_info().file_type()) {
            return Some(kind);
        }
    }

    classify_by_filename(file_name)
}

fn gfh_file_type_kind(file_type: GfhFileType) -> Option<FirmwareFileKind> {
    match file_type {
        GfhFileType::ToolAuth
        | GfhFileType::MtkDebugAuth
        | GfhFileType::SctrlCert
        | GfhFileType::RootCert => Some(FirmwareFileKind::Auth),
        GfhFileType::ArmBl | GfhFileType::ArmExtBl | GfhFileType::ApBl => {
            Some(FirmwareFileKind::Preloader)
        }
        _ => None,
    }
}

fn classify_by_filename(file_name: &str) -> Option<FirmwareFileKind> {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".auth") || lower.contains("auth") {
        return Some(FirmwareFileKind::Auth);
    }
    if lower.contains("preloader") || lower.starts_with("boot1") {
        return Some(FirmwareFileKind::Preloader);
    }
    if lower.contains("download_agent")
        || lower.contains("allinone")
        || lower.contains("mtk_da")
        || lower.starts_with("da_")
        || lower.starts_with("da-")
        || lower.starts_with("da.")
        || lower.contains("_da.")
        || lower.contains("_da_")
        || lower.contains("-da.")
        || lower.contains("-da-")
    {
        return Some(FirmwareFileKind::Da);
    }
    None
}

/// Classifies a list of dropped paths / `file://` URIs into DA / Auth /
/// Preloader slots.
pub fn classify_template_files(raw_paths: &[String]) -> ClassifiedFiles {
    let mut out = ClassifiedFiles::default();

    for raw in raw_paths {
        let local = crate::file_uri_to_path(raw);
        let path = Path::new(&local);
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| local.clone());

        let Ok(bytes) = std::fs::read(path) else {
            out.unrecognized.push(file_name);
            continue;
        };

        match classify_firmware_bytes(&bytes, &file_name) {
            Some(FirmwareFileKind::Da) => out.da = raw.clone(),
            Some(FirmwareFileKind::Auth) => out.auth = raw.clone(),
            Some(FirmwareFileKind::Preloader) => out.preloader = raw.clone(),
            None => out.unrecognized.push(file_name),
        }
    }

    out
}
