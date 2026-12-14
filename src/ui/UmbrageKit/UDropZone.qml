import QtQuick
import QtQuick.Controls
import QtQuick.Controls.impl
import QtQuick.Layouts
import UmbrageStyles 1.0
import UmbrageUtils 1.0

// Reusable drag-and-drop file target.
//
// By default (`alwaysVisible: false`) it stays invisible and passes pointer
// events through until a matching local file is dragged over it, making it
// suitable as a full-page overlay. Set `alwaysVisible: true` (or bind it to a
// manual flag) to render the drop zone persistently as a standalone field.
Item {
    id: root

    /// When false, the visual drop zone only appears while dragging a valid
    /// file over it. Set true to display the drop zone manually / persistently.
    property bool alwaysVisible: false

    /// Primary heading shown inside the drop zone.
    property string title: qsTr("Drop file here")

    /// Typographic level passed to `UText` for the primary heading ("title", "body", "label", "small").
    property string titleLevel: "title"

    /// Secondary hint shown below the title.
    property string hint: qsTr("Release to select")

    /// Optional title override while a drag is actively hovering over the zone.
    property string activeTitle: ""

    /// Optional hint override while a drag is actively hovering over the zone.
    property string activeHint: ""

    /// Optional icon displayed above the title.
    property url iconSource: ""

    /// Pixel size of the icon when `iconSource` is set.
    property int iconSize: 56

    /// Tint color for monochrome SVG icons; set to "transparent" to keep the
    /// icon's original colors.
    property color iconColor: Styles.surfaceForeground

    /// When false, only the first dropped local file is accepted and reported.
    property bool multiple: false

    /// Optional whitelist of file extensions without a leading dot (e.g.
    /// ["bin", "auth"]). Empty array accepts any local file.
    property var acceptedExtensions: []

    /// When true, clicking the visible drop zone emits `clicked()`. Disabled
    /// by default so overlay usage never steals clicks from controls beneath.
    property bool clickable: false

    /// Corner radius for the background and dashed border.
    property int radius: Styles.radiusMedium

    /// Background fill when shown in its idle state (`alwaysVisible: true`).
    property color idleBackgroundColor: Qt.rgba(Styles.surfaceVariant.r, Styles.surfaceVariant.g, Styles.surfaceVariant.b, 0.5)

    /// Background fill when an accepted drag is hovering over the zone.
    property color activeBackgroundColor: Qt.rgba(Styles.background.r, Styles.background.g, Styles.background.b, 0.9)

    /// Dashed border color when idle.
    property color idleBorderColor: Styles.outline

    /// Dashed border color when an accepted drag is hovering over the zone.
    property color activeBorderColor: Styles.surfaceForeground

    /// True while an accepted drag is hovering over the drop area.
    readonly property bool dragging: dropArea.containsDrag

    /// True while the drop zone visual is shown (either manually or by drag).
    readonly property bool shown: root.alwaysVisible || (root.enabled && root.dragging)

    /// Emitted with the first dropped local file URL (`file:///...`).
    signal fileDropped(string fileUrl)

    /// Emitted with an array of dropped local file URLs.
    signal filesDropped(var fileUrls)

    /// Emitted when clicked and `clickable` is true.
    signal clicked

    implicitWidth: Math.max(content.implicitWidth + Styles.spacing * 4, 240)
    implicitHeight: Math.max(content.implicitHeight + Styles.spacing * 4, 140)

    function extractLocalFiles(dragEvent) {
        if (!dragEvent || !dragEvent.hasUrls || !dragEvent.urls)
            return [];

        var result = [];
        var exts = root.acceptedExtensions || [];

        for (var i = 0; i < dragEvent.urls.length; ++i) {
            var raw = String(dragEvent.urls[i]);
            if (raw.indexOf("file://") !== 0)
                continue;

            if (exts.length > 0) {
                var plain = Utils.stripFileScheme(raw).toLowerCase();
                var matched = false;
                for (var j = 0; j < exts.length; ++j) {
                    var ext = String(exts[j]).toLowerCase().replace(/^\./, "");
                    if (ext !== "" && plain.endsWith("." + ext)) {
                        matched = true;
                        break;
                    }
                }
                if (!matched)
                    continue;
            }

            result.push(raw);
        }

        return result;
    }

    DropArea {
        id: dropArea

        anchors.fill: parent
        enabled: root.enabled

        onEntered: function (drag) {
            var urls = root.extractLocalFiles(drag);
            if (urls.length > 0) {
                drag.accept(Qt.CopyAction);
            } else {
                drag.accepted = false;
            }
        }

        onDropped: function (drop) {
            var urls = root.extractLocalFiles(drop);
            if (urls.length === 0) {
                drop.accepted = false;
                return;
            }

            drop.accept(Qt.CopyAction);
            var picked = root.multiple ? urls : [urls[0]];
            root.filesDropped(picked);
            root.fileDropped(picked[0]);
        }
    }

    Item {
        id: visual

        anchors.fill: parent
        opacity: root.shown ? (root.enabled ? 1.0 : 0.5) : 0.0
        visible: opacity > 0

        Behavior on opacity {
            NumberAnimation {
                duration: 120
                easing.type: Easing.OutCubic
            }
        }

        Rectangle {
            anchors.fill: parent
            radius: root.radius
            color: root.dragging ? root.activeBackgroundColor : (clickArea.containsMouse ? Styles.outlineFillHover : root.idleBackgroundColor)

            Behavior on color {
                ColorAnimation {
                    duration: 120
                }
            }
        }

        Canvas {
            id: dashedBorder

            anchors.fill: parent
            antialiasing: true

            property color strokeColor: root.dragging ? root.activeBorderColor : (clickArea.containsMouse ? Styles.outlineHover : root.idleBorderColor)
            property real strokeWidth: Styles.outlineBorderWidth
            property real cornerRadius: root.radius

            onStrokeColorChanged: requestPaint()
            onStrokeWidthChanged: requestPaint()
            onCornerRadiusChanged: requestPaint()
            onWidthChanged: requestPaint()
            onHeightChanged: requestPaint()
            onVisibleChanged: {
                if (visible)
                    requestPaint();
            }

            onPaint: {
                var ctx = getContext("2d");
                ctx.reset();

                var inset = strokeWidth / 2;
                var w = width - strokeWidth;
                var h = height - strokeWidth;
                if (w <= 0 || h <= 0)
                    return;

                var r = Math.max(0, Math.min(cornerRadius, w / 2, h / 2));

                ctx.strokeStyle = strokeColor;
                ctx.lineWidth = strokeWidth;
                ctx.lineCap = "round";
                ctx.setLineDash([8, 6]);

                ctx.beginPath();
                ctx.moveTo(inset + r, inset);
                ctx.lineTo(inset + w - r, inset);
                ctx.quadraticCurveTo(inset + w, inset, inset + w, inset + r);
                ctx.lineTo(inset + w, inset + h - r);
                ctx.quadraticCurveTo(inset + w, inset + h, inset + w - r, inset + h);
                ctx.lineTo(inset + r, inset + h);
                ctx.quadraticCurveTo(inset, inset + h, inset, inset + h - r);
                ctx.lineTo(inset, inset + r);
                ctx.quadraticCurveTo(inset, inset, inset + r, inset);
                ctx.closePath();
                ctx.stroke();
            }
        }

        ColumnLayout {
            id: content

            anchors.centerIn: parent
            width: Math.max(0, Math.min(parent.width - Styles.spacing * 2, 420))
            spacing: Styles.spacing / 2

            ColorImage {
                visible: root.iconSource.toString() !== ""
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: root.iconSize
                Layout.preferredHeight: root.iconSize
                Layout.bottomMargin: Styles.spacing / 2
                fillMode: Image.PreserveAspectFit
                source: root.iconSource
                color: root.iconColor
                opacity: root.dragging ? 1.0 : 0.85
            }

            UText {
                Layout.fillWidth: true
                level: root.titleLevel
                centered: true
                text: (root.dragging && root.activeTitle !== "") ? root.activeTitle : root.title
            }

            UText {
                property string effectiveHint: (root.dragging && root.activeHint !== "") ? root.activeHint : root.hint
                visible: effectiveHint !== ""
                Layout.fillWidth: true
                level: "small"
                centered: true
                color: root.dragging ? Styles.textPrimary : Styles.outlineHover
                opacity: root.dragging ? 0.8 : 1.0
                text: effectiveHint
            }
        }

        MouseArea {
            id: clickArea

            anchors.fill: parent
            enabled: root.clickable && root.enabled && root.shown
            hoverEnabled: enabled
            cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor

            onClicked: root.clicked()
        }
    }
}
