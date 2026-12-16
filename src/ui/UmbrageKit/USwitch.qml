import QtQuick
import QtQuick.Controls
import UmbrageStyles 1.0

Switch {
    id: root

    property bool disabled: false

    property color trackColor: Styles.surface
    property color checkedTrackColor: Styles.surfaceForeground
    property color thumbColor: Styles.surfaceForeground
    property color checkedThumbColor: Styles.background

    enabled: !root.disabled

    padding: 0
    spacing: 8

    background: null

    HoverHandler {
        cursorShape: root.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
    }

    indicator: Rectangle {
        id: track

        implicitWidth: 38
        implicitHeight: 22

        x: root.leftPadding
        y: root.topPadding + (root.availableHeight - height) / 2

        radius: height / 2
        color: {
            if (root.disabled) {
                return Styles.surfaceDisabled;
            }
            if (root.checked) {
                return root.down ? Qt.darker(root.checkedTrackColor, 1.2)
                    : root.hovered ? Qt.darker(root.checkedTrackColor, 1.08)
                    : root.checkedTrackColor;
            }
            return root.down ? Styles.surfaceVariant
                : root.hovered ? Styles.surfaceAlt
                : root.trackColor;
        }
        border.width: root.checked && !root.visualFocus ? 0 : Styles.outlineBorderWidth
        border.color: root.disabled ? Styles.surfaceDisabled
            : root.visualFocus ? Styles.surfaceForeground
            : root.hovered ? Styles.outlineHover
            : Styles.outline

        Behavior on color {
            ColorAnimation { duration: 120 }
        }

        Rectangle {
            id: thumb

            width: 16
            height: 16
            radius: height / 2
            y: (parent.height - height) / 2
            x: root.checked ? parent.width - width - 3 : 3

            color: root.disabled ? Styles.surfaceAlt
                : root.checked ? root.checkedThumbColor
                : root.thumbColor

            Behavior on x {
                NumberAnimation {
                    duration: 120
                    easing.type: Easing.InOutQuad
                }
            }

            Behavior on color {
                ColorAnimation { duration: 120 }
            }
        }
    }

    contentItem: Text {
        leftPadding: root.indicator && !root.mirrored
            ? root.indicator.width + (root.text !== "" ? root.spacing : 0)
            : 0
        rightPadding: root.indicator && root.mirrored
            ? root.indicator.width + (root.text !== "" ? root.spacing : 0)
            : 0

        text: root.text
        font.pixelSize: 14
        font.weight: 600
        color: root.disabled ? Styles.surfaceAlt : Styles.textPrimary
        verticalAlignment: Text.AlignVCenter
    }
}
