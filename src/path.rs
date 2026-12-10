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

#[cfg(test)]
mod tests {
    use super::file_uri_to_path;

    #[test]
    fn passes_plain_paths_through() {
        assert_eq!(file_uri_to_path(""), "");
        assert_eq!(file_uri_to_path("/tmp/da.bin"), "/tmp/da.bin");
        assert_eq!(
            file_uri_to_path(r"C:\Users\test\100%_backup.img"),
            r"C:\Users\test\100%_backup.img"
        );
    }

    #[cfg(unix)]
    #[test]
    fn strips_unix_file_uri() {
        assert_eq!(
            file_uri_to_path("file:///home/user/my%20file.bin"),
            "/home/user/my file.bin"
        );
        assert_eq!(
            file_uri_to_path(
                "file:///home/user/%D0%97%D0%B0%D0%B3%D1%80%D1%83%D0%B7%D0%BA%D0%B8/my%20da.bin"
            ),
            "/home/user/Загрузки/my da.bin"
        );
    }

    #[cfg(windows)]
    #[test]
    fn strips_windows_drive_file_uri_and_decodes_utf8() {
        assert_eq!(
            file_uri_to_path("file:///C:/Users/test/da.bin"),
            r"C:\Users\test\da.bin"
        );
        assert_eq!(
            file_uri_to_path("file://localhost/D:/folder/file.bin"),
            r"D:\folder\file.bin"
        );
        assert_eq!(
            file_uri_to_path(
                "file:///C:/Users/%D0%97%D0%B0%D0%B3%D1%80%D1%83%D0%B7%D0%BA%D0%B8/my%20da.bin"
            ),
            r"C:\Users\Загрузки\my da.bin"
        );
    }
}
