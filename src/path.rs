/// Converts a Qt `file://` URL string into a local filesystem path.
///
/// Plain paths (without a `file://` scheme) are returned unchanged.
/// Percent-encoded UTF-8 sequences (spaces, Cyrillic, etc.) are decoded for
/// `file://` URLs, and the leading `/` before a Windows drive letter
/// (`file:///C:/...` -> `C:/...`) is stripped.
pub fn file_uri_to_path(raw: &str) -> String {
    let Some(rest) = raw.strip_prefix("file://") else {
        return raw.to_string();
    };

    // Strip optional `localhost` authority (`file://localhost/...` -> `/...`).
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let decoded = percent_decode(rest);

    // Strip the leading `/` from Windows drive paths (`/C:/...` -> `C:/...`).
    let bytes = decoded.as_bytes();
    if bytes.len() >= 3
        && bytes[0] == b'/'
        && bytes[1].is_ascii_alphabetic()
        && bytes[2] == b':'
    {
        return decoded[1..].to_string();
    }

    // Preserve UNC network paths on Windows (`file://server/share` -> `//server/share`).
    if cfg!(windows) && !decoded.is_empty() && !decoded.starts_with('/') {
        return format!("//{decoded}");
    }

    decoded
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }

    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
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

    #[test]
    fn strips_unix_file_uri() {
        assert_eq!(
            file_uri_to_path("file:///home/user/my%20file.bin"),
            "/home/user/my file.bin"
        );
    }

    #[test]
    fn strips_windows_drive_file_uri_and_decodes_utf8() {
        assert_eq!(
            file_uri_to_path("file:///C:/Users/test/da.bin"),
            "C:/Users/test/da.bin"
        );
        assert_eq!(
            file_uri_to_path("file://localhost/D:/folder/file.bin"),
            "D:/folder/file.bin"
        );
        assert_eq!(
            file_uri_to_path(
                "file:///C:/Users/%D0%97%D0%B0%D0%B3%D1%80%D1%83%D0%B7%D0%BA%D0%B8/my%20da.bin"
            ),
            "C:/Users/Загрузки/my da.bin"
        );
    }
}
