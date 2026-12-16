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
    readonly property bool hasLogs: root.logCount > 0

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
        var flick = logScroll.contentItem;
        if (flick && flick.contentHeight > flick.height) {
            flick.contentY = flick.contentHeight - flick.height;
        }
    }

    function syncLogs(forceScrollToBottom) {
        var flick = logScroll.contentItem;
        var prevY = flick ? flick.contentY : 0;
        var atBottom = forceScrollToBottom
            || !flick
            || flick.contentHeight <= flick.height
            || (flick.contentY + flick.height >= flick.contentHeight - 24);

        var list = AppState.logs || [];
        root.logCount = list.length;
        logArea.text = list.join("\n");

        if (atBottom) {
            Qt.callLater(root.scrollToBottom);
        } else if (flick) {
            Qt.callLater(function() {
                var maxY = Math.max(0, flick.contentHeight - flick.height);
                flick.contentY = Math.min(prevY, maxY);
            });
        }
    }

    onVisibleChanged: {
        if (root.visible) {
            root.copied = false;
            root.syncLogs(true);
        }
    }

    Connections {
        target: AppState
        function onLogsChanged() {
            if (root.visible) {
                root.syncLogs(false);
            }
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

            ScrollView {
                id: logScroll
                anchors.fill: parent
                anchors.margins: Styles.spacing
                clip: true

                ScrollBar.vertical.policy: ScrollBar.AsNeeded
                ScrollBar.horizontal.policy: ScrollBar.AlwaysOff

                TextArea {
                    id: logArea

                    readOnly: true
                    selectByMouse: true
                    color: Styles.textPrimary
                    wrapMode: TextArea.Wrap
                    background: null
                    padding: 0
                    font.pixelSize: 12
                    font.family: Qt.platform.os === "osx"
                        ? "Menlo"
                        : Qt.platform.os === "windows"
                            ? "Consolas"
                            : "monospace"
                }
            }
        }
    }
}
