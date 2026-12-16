#include "icon_bridge.h"

void set_window_icon(rust::Str path) {
    QGuiApplication::setWindowIcon(
        QIcon(QString::fromUtf8(path.data(), static_cast<int>(path.size())))
    );
}

void set_clipboard_text(rust::Str text) {
    if (auto *clipboard = QGuiApplication::clipboard()) {
        clipboard->setText(
            QString::fromUtf8(text.data(), static_cast<int>(text.size()))
        );
    }
}
