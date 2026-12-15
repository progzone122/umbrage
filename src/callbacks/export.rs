use qtbridge::{QmlObject, invoke_method};

use crate::state::AppState;
use crate::templates::export::{
    ExportPayload, build_yaml, classify_template_files as classify_files,
    import_template_file as import_yaml_file,
};

/// Runs the export on a worker thread so hashing large DA files doesn't freeze
/// the UI, then reports the result back to QML.
pub fn export_template(state: &mut AppState, payload: serde_json::Value, dest: String) {
    let invoker = state.get_qml_method_invoker();

    std::thread::spawn(move || match build_export(payload, &dest) {
        Ok(path) => invoke_method!(invoker, "exportResult", true, path),
        Err(message) => invoke_method!(invoker, "exportResult", false, message),
    });
}

fn build_export(payload: serde_json::Value, dest: &str) -> Result<String, String> {
    let payload: ExportPayload = serde_json::from_value(payload)
        .map_err(|e| format!("Failed to parse export payload: {e}"))?;

    let yaml = build_yaml(&payload)?;

    let path = umbrage::file_uri_to_path(dest);
    std::fs::write(&path, yaml).map_err(|e| format!("Failed to write {path}: {e}"))?;

    Ok(path)
}

/// Runs on the UI thread once the worker finishes and forwards the result to
/// QML through a signal.
pub fn export_result(state: &mut AppState, success: bool, message: String) {
    if success {
        state.append_log(format!("Exported template: {message}"));
    } else {
        state.append_log(format!("ERROR: {message}"));
    }
    state.export_finished(success, message);
}

/// Parses an existing `meta.yml` file on a worker thread and sends the
/// imported template structure back to QML.
pub fn import_template_file(state: &mut AppState, path: String) {
    let invoker = state.get_qml_method_invoker();

    std::thread::spawn(move || match import_yaml_file(&path) {
        Ok(template) => match serde_json::to_value(&template) {
            Ok(value) => invoke_method!(invoker, "templateImportResult", true, value, String::new()),
            Err(e) => invoke_method!(
                invoker,
                "templateImportResult",
                false,
                serde_json::Value::Null,
                format!("Failed to encode imported template: {e}")
            ),
        },
        Err(message) => invoke_method!(
            invoker,
            "templateImportResult",
            false,
            serde_json::Value::Null,
            message
        ),
    });
}

/// Runs on the UI thread once template YAML import finishes.
pub fn template_import_result(
    state: &mut AppState,
    success: bool,
    template: serde_json::Value,
    error: String,
) {
    if success {
        state.append_log("Imported template YAML".to_string());
        state.template_imported(template);
    } else {
        state.append_log(format!("ERROR: {error}"));
        state.template_import_failed(error);
    }
}

/// Classifies dropped firmware files (DA / Auth / Preloader) on a worker thread
/// so reading large DA images does not stall the UI thread.
pub fn classify_template_files(state: &mut AppState, paths: serde_json::Value) {
    let raw_paths: Vec<String> = match serde_json::from_value(paths) {
        Ok(list) => list,
        Err(e) => {
            state.append_log(format!("ERROR: Failed to parse dropped file list: {e}"));
            return;
        }
    };

    let invoker = state.get_qml_method_invoker();

    std::thread::spawn(move || {
        let classified = classify_files(&raw_paths);
        if let Ok(value) = serde_json::to_value(&classified) {
            invoke_method!(invoker, "templateFilesClassifiedResult", value);
        }
    });
}

/// Runs on the UI thread once dropped firmware files have been classified.
pub fn template_files_classified_result(state: &mut AppState, result: serde_json::Value) {
    state.template_files_classified(result);
}
