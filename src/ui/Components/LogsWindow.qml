pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import umbrage
import UmbrageStyles 1.0
import UmbrageKit 1.0

ApplicationWindow {
    id: root

    visible: false
    title: qsTr("Logs")

    width: 720
    height: 460
    minimumWidth: 480
    minimumHeight: 300

    topPadding: Styles.spacing
    bottomPadding: Styles.spacing
    leftPadding: Styles.spacing
    rightPadding: Styles.spacing

    background: Rectangle {
        color: Styles.background
    }

    property int logCount: 0
    property bool copied: false
    property bool needsFullSync: true
    property bool scrollPending: false
    readonly property int maxLogLines: 10000
    readonly property bool hasLogs: root.logCount > 0
    readonly property string monoFont: Qt.platform.os === "osx"
        ? "Menlo"
        : Qt.platform.os === "windows"
            ? "Consolas"
            : "monospace"

    ListModel {
        id: logModel
    }

    function openWindow() {
        if (root.visibility === Window.Minimized) {
            root.showNormal();
        } else {
            root.show();
        }
        root.raise();
        root.requestActivate();
    }

    function scrollToBottom() {
        root.scrollPending = false;
        if (logModel.count > 0) {
            logList.positionViewAtEnd();
        }
    }

    function fullSync(forceScrollToBottom) {
        var list = AppState.logs || [];
        logModel.clear();
        if (list.length > 0) {
            var items = [];
            for (var i = 0; i < list.length; ++i) {
                items.push({ line: list[i] });
            }
            logModel.append(items);
        }
        root.logCount = logModel.count;
        root.needsFullSync = false;

        if (forceScrollToBottom) {
            root.scrollPending = true;
            Qt.callLater(root.scrollToBottom);
        }
    }

    function appendLines(lines) {
        if (!lines || lines.length === 0) {
            return;
        }
        if (!root.visible) {
            root.needsFullSync = true;
            return;
        }
        if (root.needsFullSync) {
            root.fullSync(true);
            return;
        }

        var atBottom = root.scrollPending
            || logList.atYEnd
            || logList.contentHeight <= logList.height
            || (logList.contentY + logList.height >= logList.originY + logList.contentHeight - 24);

        if (lines.length >= root.maxLogLines) {
            logModel.clear();
            var start = lines.length - root.maxLogLines;
            var replacement = [];
            for (var i = start; i < lines.length; ++i) {
                replacement.push({ line: lines[i] });
            }
            logModel.append(replacement);
        } else {
            var items = [];
            for (var j = 0; j < lines.length; ++j) {
                items.push({ line: lines[j] });
            }
            logModel.append(items);

            var excess = logModel.count - root.maxLogLines;
            if (excess > 0) {
                logModel.remove(0, excess);
            }
        }

        root.logCount = logModel.count;

        if (atBottom) {
            root.scrollPending = true;
            Qt.callLater(root.scrollToBottom);
        }
    }

    onVisibleChanged: {
        if (root.visible) {
            root.copied = false;
            if (root.needsFullSync) {
                root.fullSync(true);
            } else {
                root.scrollPending = true;
                Qt.callLater(root.scrollToBottom);
            }
        }
    }

    Connections {
        target: AppState
        function onLogsAppended(lines) {
            root.appendLines(lines);
        }
        function onLogsCleared() {
            logModel.clear();
            root.logCount = 0;
            root.needsFullSync = false;
            root.scrollPending = false;
        }
    }

    Shortcut {
        sequences: [StandardKey.Close]
        onActivated: root.close()
    }

    Timer {
        id: copiedResetTimer
        interval: 1500
        repeat: false
        onTriggered: root.copied = false
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: Styles.spacing

        RowLayout {
            Layout.fillWidth: true
            spacing: Styles.spacing

            Image {
                source: "qrc:/assets/terminal_icon.svg"
                Layout.preferredWidth: 20
                Layout.preferredHeight: 20
                sourceSize.width: 20
                sourceSize.height: 20
                fillMode: Image.PreserveAspectFit
            }

            UText {
                level: "title"
                text: qsTr("Logs")
            }

            UText {
                visible: root.hasLogs
                level: "small"
                color: Styles.surfaceHigh
                text: qsTr("%1 lines").arg(root.logCount)
            }

            Item {
                Layout.fillWidth: true
            }

            USwitch {
                id: verboseSwitch
                text: qsTr("Verbose")
                checked: AppState.verbose_logs
                onToggled: {
                    AppState.setVerboseLogs(checked);
                    checked = Qt.binding(function() {
                        return AppState.verbose_logs;
                    });
                }
            }

            UButton {
                text: root.copied ? qsTr("Copied") : qsTr("Copy")
                disabled: !root.hasLogs
                onClicked: {
                    AppState.copyLogs();
                    root.copied = true;
                    copiedResetTimer.restart();
                }
            }

            UButton {
                text: qsTr("Clear")
                iconPath: "qrc:/assets/trash-icon.svg"
                iconDisplay: Button.TextBesideIcon
                outline: true
                disabled: !root.hasLogs
                onClicked: {
                    copiedResetTimer.stop();
                    root.copied = false;
                    AppState.clearLogs();
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true

            color: "black"
            radius: Styles.radiusMedium
            border.width: 2
            border.color: Styles.outline

            UText {
                anchors.centerIn: parent
                visible: !root.hasLogs
                level: "small"
                color: Styles.surfaceHigh
                text: qsTr("No logs yet.")
            }

            ListView {
                id: logList
                anchors.fill: parent
                anchors.margins: Styles.spacing
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: logModel
                spacing: 2

                ScrollBar.vertical: ScrollBar {
                    id: logScrollBar
                    policy: ScrollBar.AsNeeded
                }

                delegate: TextEdit {
                    required property string line

                    width: Math.max(0, logList.width - (logScrollBar.visible ? logScrollBar.width + 4 : 0))
                    readOnly: true
                    selectByMouse: true
                    text: line
                    textFormat: TextEdit.PlainText
                    color: Styles.textPrimary
                    selectionColor: Styles.badgeRead
                    selectedTextColor: Styles.textPrimary
                    wrapMode: TextEdit.Wrap
                    font.pixelSize: 12
                    font.family: root.monoFont
                }
            }
        }
    }
}
