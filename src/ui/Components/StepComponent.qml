import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Qt.labs.platform
import umbrage
import UmbrageStyles 1.0
import UmbrageKit 1.0

Page {
    id: page

    background: null

    property int step: 0
    property string stepTitle: ""
    property string stepText: ""
    property url stepImage: ""

    // On the last step goNext() emits finishedRequested() instead.
    property bool isLastStep: false

    // Enables drag-and-drop file selection on this step.
    property bool acceptsFile: false
    property string dropTitle: ""
    // Allows showing the drop zone manually instead of only during drag.
    property bool showDropZone: false

    // Buttons supplied as { text, onClicked }.
    property var buttons: []

    signal nextRequested(int nextStep)
    signal finishedRequested
    signal backRequested

    RowLayout {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.verticalCenter: parent.verticalCenter
        width: Math.min(parent.width - 48, 660)
        spacing: 20

        Image {
            Layout.preferredWidth: 230
            Layout.alignment: Qt.AlignVCenter
            Layout.leftMargin: -60
            fillMode: Image.PreserveAspectFit
            source: page.stepImage
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignCenter
            spacing: 8

            UText {
                Layout.fillWidth: true
                level: "title"
                text: page.stepTitle
            }

            UText {
                Layout.fillWidth: true
                level: "body"
                text: page.stepText
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10

                Repeater {
                    model: page.buttons

                    delegate: UButton {
                        text: modelData.text
                        outline: modelData.outline
                        onClicked: modelData.onClicked(page)
                    }
                }

                UText {
                    visible: page.acceptsFile
                    Layout.alignment: Qt.AlignVCenter
                    Layout.fillWidth: true
                    level: "small"
                    color: Qt.lighter(Styles.surfaceForeground, 0.7)
                    text: qsTr("or drag&drop file here")
                }
            }
        }
    }

    UDropZone {
        id: dropZone

        anchors.fill: parent
        z: 10

        enabled: page.acceptsFile && (!page.StackView.view || page.StackView.status === StackView.Active)
        alwaysVisible: page.showDropZone
        title: page.dropTitle !== "" ? page.dropTitle : qsTr("Drop file here")
        hint: qsTr("Release to select")
        iconSource: page.stepImage

        onFileDropped: function (fileUrl) {
            page.selectFile(fileUrl);
        }
    }

    FileDialog {
        id: fileDialog
        property int step: 0
        title: "Choose file"
        fileMode: FileDialog.OpenFile

        onAccepted: {
            page.selectFile(fileDialog.file.toString());
        }
    }

    function selectFile(path) {
        if (!path)
            return;
        page.setCurrentFile(path);
        console.log("index: " + page.step);
        console.log("File selected: " + path);
        page.goNext();
    }

    function goNext() {
        if (page.isLastStep) {
            page.finishedRequested();
        } else {
            page.nextRequested(page.step + 1);
        }
    }

    function setCurrentFile(path) {
        switch (page.step) {
        case 1:
            AppState.da_file = path;
            break;
        case 2:
            AppState.auth_file = path;
            break;
        case 3:
            AppState.preloader_file = path;
            break;
        }
    }

    function chooseFile() {
        fileDialog.step = page.step;
        fileDialog.open();
    }

    function skip() {
        page.setCurrentFile("");
        page.goNext();
    }
}
