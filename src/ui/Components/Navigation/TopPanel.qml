import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import umbrage
import UmbrageStyles 1.0
import Components 1.0
import UmbrageKit 1.0

RowLayout {
    id: root

    property bool show_step_badges: true

    signal daClicked
    signal authClicked
    signal preloaderClicked

    spacing: Styles.spacing

    Row {
        visible: root.show_step_badges
        spacing: Styles.spacing

        UButton {
            iconPath: "qrc:/assets/da_icon.svg"
            iconDisplay: Button.TextBesideIcon
            text: AppState.da_file.split('/').pop()
            onClicked: root.daClicked()
        }

        UButton {
            iconPath: "qrc:/assets/auth_icon.svg"
            iconDisplay: Button.TextBesideIcon
            text: AppState.auth_file.split('/').pop()
            onClicked: root.authClicked()
        }

        UButton {
            iconPath: "qrc:/assets/preloader_icon.svg"
            iconDisplay: Button.TextBesideIcon
            text: AppState.preloader_file.split('/').pop()
            onClicked: root.preloaderClicked()
        }
    }

    Item {
        Layout.fillWidth: true
    }
}
