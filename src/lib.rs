pub mod connection;
pub mod templates;
use url::Url;

/// Converts a Qt `file://` URL string into a local filesystem path.
///
/// Plain paths (without a `file://` scheme) are returned unchanged
pub fn file_uri_to_path(raw: &str) -> String {
    if let Ok(parsed) = Url::parse(raw)
        && parsed.scheme() == "file"
        && let Ok(path) = parsed.to_file_path()
    {
        return path.to_string_lossy().into_owned();
    }

    raw.to_string()
}
