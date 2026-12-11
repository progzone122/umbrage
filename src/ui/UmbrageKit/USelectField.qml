import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import UmbrageStyles 1.0

// Dropdown selector field styled like UInputField and UChooserField.
// Set `options` to an array of `{ text, value }` and bind `value`.
ColumnLayout {
    id: root

    /// Field label.
    property string title: ""
    /// Options array: `{ text, value }`.
    property var options: []
    /// Currently selected option value.
    property string value: ""

    signal valueSelected(string value)

    UText {
        level: "title"
        text: root.title
    }

    Rectangle {
        id: selector

        Layout.fillWidth: true
        Layout.preferredHeight: 44
        Layout.alignment: Qt.AlignTop

        focus: true
        activeFocusOnTab: true

        radius: Styles.radiusMedium
        color: menu.opened || selector.activeFocus ? Qt.darker(Styles.surfaceHigh, 1.2) : selectorMouse.pressed ? Qt.darker(Styles.surfaceHigh, 1.15) : selectorMouse.containsMouse ? Qt.lighter(Styles.surfaceHigh, 1.1) : Styles.surfaceHigh

        MouseArea {
            id: selectorMouse

            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor

            onClicked: {
                selector.forceActiveFocus();
                if (menu.opened)
                    menu.close();
                else
                    menu.open();
            }
        }

        Keys.onSpacePressed: menu.opened ? menu.close() : menu.open()
        Keys.onReturnPressed: menu.opened ? menu.close() : menu.open()
        Keys.onEnterPressed: menu.opened ? menu.close() : menu.open()

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: Styles.spacing

            Label {
                Layout.fillWidth: true

                text: root.currentLabel()
                color: Styles.textPrimary
                font.pixelSize: 16
                font.weight: 600
                verticalAlignment: Text.AlignVCenter
                elide: Text.ElideRight
            }

            Label {
                text: menu.opened ? "▴" : "▾"
                color: Styles.surfaceForeground
                font.pixelSize: 16
                verticalAlignment: Text.AlignVCenter
            }
        }

        UPopupMenu {
            id: menu

            x: 0
            y: selector.height + Styles.spacing / 2
            width: selector.width

            model: root.popupModel()

            onActionTriggered: function (action) {
                if (root.value !== action) {
                    root.value = action;
                    root.valueSelected(action);
                }
            }
        }
    }

    function currentLabel() {
        for (var i = 0; i < root.options.length; ++i) {
            if (root.options[i].value === root.value)
                return root.options[i].text;
        }
        return root.options.length > 0 ? root.options[0].text : "";
    }

    function popupModel() {
        var result = [];
        for (var i = 0; i < root.options.length; ++i) {
            result.push({
                text: root.options[i].text,
                action: root.options[i].value
            });
        }
        return result;
    }
}
