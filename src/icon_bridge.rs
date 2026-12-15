// Copyright (C) 2026 The Qt Company Ltd.
// SPDX-License-Identifier: LicenseRef-Qt-Commercial OR LGPL-3.0-only

/// Small C++ bridge for `QGuiApplication` helpers that qtbridge does not expose
/// (window icon and system clipboard).
#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("src/icon_bridge.h");

        fn set_window_icon(path: &str);
        fn set_clipboard_text(text: &str);
    }
}

pub fn set_window_icon(path: &str) {
    ffi::set_window_icon(path);
}

pub fn set_clipboard_text(text: &str) {
    ffi::set_clipboard_text(text);
}
