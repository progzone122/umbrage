import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import umbrage
import UmbrageStyles 1.0
import UmbrageUtils 1.0
import Components 1.0
import UmbrageKit 1.0

Item {
    id: root

    // { name, description, da, auth, preloader, default }
    property var version: ({})

    signal backRequested

    Layout.fillWidth: true
    Layout.fillHeight: true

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

            UInputField {
                Layout.fillWidth: true
                title: "Version name"
                placeholder: "Carbonara Exploit / Unlocked BL / Official Signed Flashing"
                value: root.version.name ? root.version.name : ""
                onValueChanged: root.version.name = value
            }

            UInputField {
                Layout.fillWidth: true
                title: "Version description"
                placeholder: "Enter a few words about this files. Are there any restrictions?"
                value: root.version.description ? root.version.description : ""
                onValueChanged: root.version.description = value
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Styles.spacing

                UChooserField {
                    id: daChooser
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.minimumWidth: 0
                    title: "DA"
                    icon: "qrc:/assets/da_icon.svg"
                    clearable: true
                    value: root.version.da
                    onValueChanged: root.version.da = value
                }
                UChooserField {
                    id: authChooser
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.minimumWidth: 0
                    title: "Auth"
                    icon: "qrc:/assets/auth_icon.svg"
                    clearable: true
                    value: root.version.auth
                    onValueChanged: root.version.auth = value
                }

                UChooserField {
                    id: preloaderChooser
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.minimumWidth: 0
                    title: "Preloader"
                    icon: "qrc:/assets/preloader_icon.svg"
                    clearable: true
                    value: root.version.preloader
                    onValueChanged: root.version.preloader = value
                }
            }

            UText {
                Layout.fillWidth: true
                level: "small"
                color: Qt.lighter(Styles.surfaceForeground, 0.7)
                text: qsTr("Or drag&drop DA, Auth, or Preloader files here")
            }

            UCheckRow {
                Layout.fillWidth: true
                text: "Recommend this as the default version"
                checked: root.version.default
                onCheckedChanged: root.version.default = checked
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
            }
        }
    }

    Item {
        id: dropOverlay

        anchors.fill: parent
        anchors.margins: Styles.spacing / 2
        z: 10

        readonly property bool dropEnabled: root.visible && (!root.StackView.view || root.StackView.status === StackView.Active)
        readonly property bool active: gapCatcher.containsDrag || daDropZone.dragging || authDropZone.dragging || preloaderDropZone.dragging

        function hasLocalFiles(dragEvent) {
            if (!dragEvent || !dragEvent.hasUrls || !dragEvent.urls)
                return false;
            for (var i = 0; i < dragEvent.urls.length; ++i) {
                if (String(dragEvent.urls[i]).indexOf("file://") === 0)
                    return true;
            }
            return false;
        }

        Rectangle {
            anchors.fill: parent
            radius: Styles.radiusMedium
            color: Qt.rgba(Styles.background.r, Styles.background.g, Styles.background.b, 0.85)
            opacity: dropOverlay.active ? 1.0 : 0.0
            visible: opacity > 0

            Behavior on opacity {
                NumberAnimation {
                    duration: 120
                    easing.type: Easing.OutCubic
                }
            }
        }

        // Keeps the 3-zone overlay visible while dragging across margins or
        // spacing between zones.
        DropArea {
            id: gapCatcher

            anchors.fill: parent
            enabled: dropOverlay.dropEnabled

            onEntered: function (drag) {
                if (dropOverlay.hasLocalFiles(drag)) {
                    drag.accept(Qt.CopyAction);
                } else {
                    drag.accepted = false;
                }
            }

            onDropped: function (drop) {
                drop.accepted = false;
            }
        }

        RowLayout {
            anchors.fill: parent
            anchors.margins: Styles.spacing
            spacing: Styles.spacing

            UDropZone {
                id: daDropZone

                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                Layout.minimumWidth: 0

                enabled: dropOverlay.dropEnabled
                alwaysVisible: dropOverlay.active
                title: qsTr("DA")
                hint: qsTr("Drop DA file")
                activeHint: qsTr("Release to set DA")
                iconSource: "qrc:/assets/da_icon.svg"
                iconSize: 44

                onFileDropped: function (fileUrl) {
                    root.setFileSlot(daChooser, fileUrl);
                }
            }

            UDropZone {
                id: authDropZone

                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                Layout.minimumWidth: 0

                enabled: dropOverlay.dropEnabled
                alwaysVisible: dropOverlay.active
                title: qsTr("Auth")
                hint: qsTr("Drop Auth file")
                activeHint: qsTr("Release to set Auth")
                iconSource: "qrc:/assets/auth_icon.svg"
                iconSize: 44

                onFileDropped: function (fileUrl) {
                    root.setFileSlot(authChooser, fileUrl);
                }
            }

            UDropZone {
                id: preloaderDropZone

                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                Layout.minimumWidth: 0

                enabled: dropOverlay.dropEnabled
                alwaysVisible: dropOverlay.active
                title: qsTr("Preloader")
                hint: qsTr("Drop Preloader file")
                activeHint: qsTr("Release to set Preloader")
                iconSource: "qrc:/assets/preloader_icon.svg"
                iconSize: 44

                onFileDropped: function (fileUrl) {
                    root.setFileSlot(preloaderChooser, fileUrl);
                }
            }
        }
    }

    function setFileSlot(chooser, fileUrl) {
        if (!fileUrl)
            return;
        chooser.value = {
            path: fileUrl,
            name: "",
            sha256: ""
        };
    }
}
