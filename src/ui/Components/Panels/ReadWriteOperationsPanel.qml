import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import UmbrageStyles 1.0
import UmbrageUtils 1.0
import Components 1.0
import UmbrageKit 1.0

// Right-hand panel showing queued raw address read/write operations.
// The caller supplies `operations` as an array of:
// { action: "read" | "write" | "erase", startAddress, endAddress, file }
Item {
    id: root

    Layout.fillWidth: true
    Layout.fillHeight: true

    property var operations: []

    signal backRequested
    signal addOperationRequested
    signal editOperationRequested(int index)
    signal removeOperationRequested(int index)
    signal runRequested

    Rectangle {
        anchors.fill: parent
        anchors.margins: Styles.spacing / 2

        color: Styles.surface
        radius: Styles.radiusMedium
        border.width: 4
        border.color: Styles.surface

        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Styles.spacing
            spacing: Styles.spacing

            RowLayout {
                Layout.fillWidth: true
                Layout.alignment: Qt.AlignTop
                spacing: Styles.spacing

                UButton {
                    Layout.preferredWidth: 48
                    Layout.preferredHeight: 48

                    text: "◀ "
                    backgroundColor: Styles.surfaceHigh
                    radius: width / 2

                    onClicked: root.backRequested()
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Styles.spacing

                UText {
                    Layout.fillWidth: true
                    level: "title"
                    text: qsTr("Operations")
                }

                UButton {
                    Layout.preferredWidth: 40
                    Layout.preferredHeight: 40

                    text: "+"
                    font.pixelSize: 20
                    padding: 0
                    backgroundColor: Styles.surfaceHigh
                    radius: width / 2

                    onClicked: root.addOperationRequested()
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true

                color: Styles.surfaceVariant
                radius: Styles.radiusMedium
                border.width: 4
                border.color: Styles.surface

                UText {
                    anchors.centerIn: parent
                    width: parent.width - Styles.spacing * 4
                    visible: root.operations.length === 0
                    level: "label"
                    centered: true
                    color: Styles.surfaceAlt
                    text: qsTr("No operations yet. Press + to add one.")
                }

                Flickable {
                    id: flickable

                    anchors.fill: parent
                    anchors.margins: Styles.spacing
                    visible: root.operations.length > 0

                    contentWidth: width
                    contentHeight: listColumn.implicitHeight
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds

                    ScrollBar.vertical: ScrollBar {
                        policy: ScrollBar.AsNeeded
                    }

                    ColumnLayout {
                        id: listColumn

                        width: parent.width
                        spacing: Styles.spacing / 2

                        Repeater {
                            model: root.operations

                            delegate: Rectangle {
                                id: row

                                Layout.fillWidth: true
                                Layout.preferredHeight: contentRow.implicitHeight + Styles.spacing
                                Layout.minimumHeight: 48

                                color: rowMouse.pressed ? Qt.lighter(Styles.surface, 1.1) : rowMouse.containsMouse ? Qt.lighter(Styles.surface, 1.05) : Styles.surface
                                radius: Styles.radiusMedium

                                MouseArea {
                                    id: rowMouse

                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: root.editOperationRequested(index)
                                }

                                RowLayout {
                                    id: contentRow

                                    anchors.fill: parent
                                    anchors.leftMargin: Styles.spacing
                                    anchors.rightMargin: Styles.spacing / 2
                                    spacing: Styles.spacing

                                    Rectangle {
                                        Layout.preferredWidth: 58
                                        Layout.preferredHeight: 26
                                        Layout.alignment: Qt.AlignVCenter

                                        radius: 6
                                        color: modelData.action === "write" ? Styles.badgeWrite : modelData.action === "erase" ? Styles.badgeErase : Styles.badgeRead

                                        Text {
                                            anchors.centerIn: parent
                                            text: modelData.action === "write" ? qsTr("WRITE") : modelData.action === "erase" ? qsTr("ERASE") : qsTr("READ")
                                            color: Styles.surfaceForeground
                                            font.pixelSize: 11
                                            font.weight: 700
                                        }
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        Layout.minimumWidth: 0
                                        Layout.alignment: Qt.AlignVCenter
                                        spacing: 2

                                        Label {
                                            Layout.fillWidth: true
                                            text: modelData.startAddress + " - " + modelData.endAddress
                                            color: Styles.surfaceForeground
                                            font.pixelSize: 15
                                            font.weight: 700
                                            verticalAlignment: Text.AlignVCenter
                                            elide: Text.ElideRight
                                        }

                                        Label {
                                            Layout.fillWidth: true
                                            visible: modelData.action !== "erase" && modelData.file !== undefined && modelData.file !== ""
                                            text: modelData.file ? ((modelData.action === "write" ? "← " : "→ ") + Utils.stripFileScheme(modelData.file)) : ""
                                            color: Qt.lighter(Styles.surfaceForeground, 0.7)
                                            font.pixelSize: 12
                                            elide: Text.ElideMiddle
                                            verticalAlignment: Text.AlignVCenter
                                        }
                                    }

                                    UButton {
                                        Layout.alignment: Qt.AlignVCenter

                                        iconDisplay: Button.IconOnly
                                        iconPath: "qrc:/assets/trash-icon.svg"
                                        onClicked: root.removeOperationRequested(index)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            UButton {
                Layout.fillWidth: true
                Layout.preferredHeight: 48

                iconDisplay: Button.TextBesideIcon
                iconPath: "qrc:/assets/flash-icon.svg"
                text: qsTr("Run")
                backgroundColor: Styles.surfaceHigh
                disabled: root.operations.length === 0

                onClicked: root.runRequested()
            }
        }
    }
}
