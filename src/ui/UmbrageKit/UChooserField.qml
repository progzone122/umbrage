import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Qt.labs.platform
import UmbrageStyles 1.0
import UmbrageUtils 1.0

ColumnLayout {
    id: root

    /// Field label.
    property string title: "Undefined title"
    /// Hint shown when the field is empty.
    property string placeholder: qsTr("Choose file")
    /// FileDialog window title.
    property string dialogTitle: qsTr("Choose file")
    /// FileDialog mode (FileDialog.OpenFile or FileDialog.SaveFile).
    property int fileMode: FileDialog.OpenFile
    /// Suggested file name for SaveFile dialogs.
    property string defaultFileName: ""
    /// Default suffix for SaveFile dialogs (e.g. "bin").
    property string defaultSuffix: ""
    /// File slot: { path, name, sha256 }. `path` is a local file; `name` and
    /// `sha256` come from the repository when there is no local file.
    property var value: ({
            path: "",
            name: "",
            sha256: ""
        })
    /// Chooser button icon
    property string icon: "qrc:/assets/da_icon.svg"
    /// Enables dropping a local file directly onto the chooser field.
    /// Defaults to true for open-file pickers and false for save-file pickers.
    property bool acceptDrop: root.fileMode === FileDialog.OpenFile
    /// Optional extension filter passed through to `UDropZone`.
    property var acceptedExtensions: []

    UText {
        level: "title"
        text: root.title
    }

    UButton {
        id: input

        Layout.fillWidth: true
        Layout.preferredHeight: 44
        Layout.alignment: Qt.AlignTop

        backgroundColor: Styles.surfaceHigh
        radius: Styles.radiusMedium

        iconDisplay: Button.TextBesideIcon
        iconPath: root.icon
        text: {
            if (root.value && root.value.path)
                return Utils.baseName(root.value.path);
            if (root.value && root.value.name)
                return root.value.name;
            return root.placeholder;
        }

        contentAlignment: Qt.AlignLeft

        font.pixelSize: 16
        font.weight: 600

        padding: 12

        activeFocusOnTab: true

        onClicked: {
            if (root.fileMode === FileDialog.SaveFile && root.defaultFileName !== "") {
                var dir = StandardPaths.writableLocation(StandardPaths.DocumentsLocation);
                if (dir === "")
                    dir = StandardPaths.writableLocation(StandardPaths.HomeLocation);
                fileDialog.folder = dir;
                fileDialog.currentFile = dir + "/" + root.defaultFileName;
            }
            fileDialog.open();
        }

        UDropZone {
            anchors.fill: parent
            z: 10

            enabled: root.acceptDrop
            alwaysVisible: false
            radius: input.radius
            title: qsTr("Drop here")
            titleLevel: "small"
            hint: ""
            acceptedExtensions: root.acceptedExtensions

            onFileDropped: function (fileUrl) {
                root.value = {
                    path: fileUrl,
                    name: "",
                    sha256: ""
                };
            }
        }
    }

    FileDialog {
        id: fileDialog

        title: root.dialogTitle
        fileMode: root.fileMode
        defaultSuffix: root.defaultSuffix

        onAccepted: {
            root.value = {
                path: fileDialog.file.toString(),
                name: "",
                sha256: ""
            };
        }
    }
}
