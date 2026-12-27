import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Qt.labs.platform
import UmbrageStyles 1.0
import UmbrageUtils 1.0
import Components 1.0
import UmbrageKit 1.0

// Form panel for creating or editing a raw address read/write/erase operation.
Item {
    id: root

    Layout.fillWidth: true
    Layout.fillHeight: true

    // -1 when adding a new operation; >= 0 when editing an existing entry.
    property int editingIndex: -1

    property string startAddress: ""
    property string endAddress: ""
    property string action: "read"
    property string filePath: ""

    readonly property string cleanStart: root.cleanHex(root.startAddress)
    readonly property string cleanEnd: root.cleanHex(root.endAddress)
    readonly property bool startValid: root.cleanStart !== ""
    readonly property bool endValid: root.cleanEnd !== ""
    readonly property bool rangeValid: root.startValid && root.endValid && root.compareHex(root.cleanStart, root.cleanEnd) < 0
    readonly property bool fileValid: root.filePath.trim() !== ""
    readonly property bool canSave: root.rangeValid && (root.action === "erase" || root.fileValid)

    readonly property string validationError: {
        if (root.startAddress.trim() !== "" && !root.startValid)
            return qsTr("Start address must be a valid hex value (e.g. 0x02234).");
        if (root.endAddress.trim() !== "" && !root.endValid)
            return qsTr("End address must be a valid hex value (e.g. 0xefef3f).");
        if (root.startValid && root.endValid && !root.rangeValid)
            return qsTr("End address must be greater than start address.");
        return "";
    }

    signal backRequested
    signal operationSaved(var operation, int editingIndex)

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

                UInputField {
                    Layout.fillWidth: true
                    title: qsTr("Start address")
                    placeholder: "0x00000"
                    value: root.startAddress
                    onValueChanged: root.startAddress = value
                }

                UInputField {
                    Layout.fillWidth: true
                    title: qsTr("End address")
                    placeholder: "0x00000"
                    value: root.endAddress
                    onValueChanged: root.endAddress = value
                }
            }

            USelectField {
                Layout.fillWidth: true
                title: qsTr("Action")
                value: root.action
                options: [
                    {
                        text: qsTr("Read"),
                        value: "read"
                    },
                    {
                        text: qsTr("Write"),
                        value: "write"
                    },
                    {
                        text: qsTr("Erase"),
                        value: "erase"
                    }
                ]

                onValueSelected: function (val) {
                    root.action = val;
                    root.filePath = "";
                    fileChooser.value = {
                        path: "",
                        name: "",
                        sha256: ""
                    };
                }
            }

            UChooserField {
                id: fileChooser

                visible: root.action !== "erase"
                Layout.fillWidth: true
                title: root.action === "write" ? qsTr("Input file") : qsTr("Output file")
                placeholder: root.action === "write" ? qsTr("Choose file to write") : qsTr("Choose output file")
                dialogTitle: root.action === "write" ? qsTr("Choose file to write") : qsTr("Save read output")
                icon: "qrc:/assets/choose-dir-icon.svg"
                fileMode: root.action === "write" ? FileDialog.OpenFile : FileDialog.SaveFile
                defaultFileName: root.action === "read" ? root.suggestedFileName() : ""
                defaultSuffix: root.action === "read" ? "bin" : ""
                value: ({
                        path: root.filePath,
                        name: "",
                        sha256: ""
                    })

                onValueChanged: {
                    var next = value && value.path ? value.path : "";
                    if (root.filePath !== next)
                        root.filePath = next;
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: (root.action === "write" && root.filePath === "") || (root.action !== "erase" && root.filePath !== "") || root.validationError !== "" || root.rangeValid
                spacing: 4

                UText {
                    Layout.fillWidth: true
                    visible: root.action === "write" && root.filePath === ""
                    level: "small"
                    color: Qt.lighter(Styles.surfaceForeground, 0.7)
                    text: qsTr("Or drag&drop input file here")
                }

                UText {
                    Layout.fillWidth: true
                    visible: root.action !== "erase" && root.filePath !== ""
                    level: "small"
                    color: Qt.lighter(Styles.surfaceForeground, 0.7)
                    elide: Text.ElideMiddle
                    wrapMode: Text.NoWrap
                    text: Utils.stripFileScheme(root.filePath)
                }

                UText {
                    Layout.fillWidth: true
                    visible: root.validationError !== ""
                    level: "small"
                    color: Styles.error
                    text: root.validationError
                }

                UText {
                    Layout.fillWidth: true
                    visible: root.validationError === "" && root.rangeValid
                    level: "small"
                    color: Qt.lighter(Styles.surfaceForeground, 0.7)
                    text: root.rangeSummary()
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
            }

            UButton {
                Layout.fillWidth: true
                Layout.preferredHeight: 48

                text: qsTr("Done")
                backgroundColor: Styles.surfaceHigh
                disabled: !root.canSave

                onClicked: root.save()
            }
        }
    }

    UDropZone {
        id: dropZone

        anchors.fill: parent
        anchors.margins: Styles.spacing / 2
        z: 10

        enabled: root.action === "write" && root.visible && (!root.StackView.view || root.StackView.status === StackView.Active)
        title: qsTr("Drop input file")
        hint: qsTr("Release to select file to write")
        iconSource: fileChooser.icon

        onFileDropped: function (fileUrl) {
            fileChooser.value = {
                path: fileUrl,
                name: "",
                sha256: ""
            };
        }
    }

    // Strips an optional `0x` prefix and validates 1..16 hex digits.
    function cleanHex(raw) {
        if (typeof raw !== "string")
            return "";
        var trimmed = raw.trim();
        if (trimmed === "")
            return "";
        if (trimmed.indexOf("0x") === 0 || trimmed.indexOf("0X") === 0)
            trimmed = trimmed.substring(2);
        if (!/^[0-9a-fA-F]{1,16}$/.test(trimmed))
            return "";
        return trimmed.toLowerCase();
    }

    // Compares two cleaned hex strings without IEEE-754 precision loss.
    function compareHex(a, b) {
        var sa = a.replace(/^0+/, "") || "0";
        var sb = b.replace(/^0+/, "") || "0";
        if (sa.length !== sb.length)
            return sa.length < sb.length ? -1 : 1;
        if (sa === sb)
            return 0;
        return sa < sb ? -1 : 1;
    }

    function formatSize(bytes) {
        var units = ["B", "KB", "MB", "GB", "TB"];
        var value = Number(bytes);
        var unit = 0;
        while (value >= 1024 && unit < units.length - 1) {
            value /= 1024;
            unit++;
        }
        if (unit === 0)
            return Math.round(value) + units[unit];
        return value.toFixed(1) + units[unit];
    }

    function rangeSummary() {
        if (!root.rangeValid)
            return "";
        if (typeof BigInt === "function") {
            var diff = BigInt("0x" + root.cleanEnd) - BigInt("0x" + root.cleanStart);
            return qsTr("Length: %1 (0x%2)").arg(root.formatSize(diff)).arg(diff.toString(16));
        }
        var fallback = parseInt(root.cleanEnd, 16) - parseInt(root.cleanStart, 16);
        return qsTr("Length: %1 (0x%2)").arg(root.formatSize(fallback)).arg(fallback.toString(16));
    }

    function suggestedFileName() {
        if (root.rangeValid)
            return "read_0x" + root.cleanStart + "_0x" + root.cleanEnd + ".bin";
        return "dump.bin";
    }

    function save() {
        if (!root.canSave)
            return;
        root.operationSaved({
            action: root.action,
            startAddress: "0x" + root.cleanStart,
            endAddress: "0x" + root.cleanEnd,
            file: root.action === "erase" ? "" : root.filePath
        }, root.editingIndex);
    }
}
