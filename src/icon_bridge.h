#pragma once

#include "umbrage/src/icon_bridge.rs.h"

#include <QClipboard>
#include <QGuiApplication>
#include <QIcon>
#include <QString>

void set_window_icon(rust::Str path);
void set_clipboard_text(rust::Str text);
