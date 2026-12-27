import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import umbrage
import UmbrageStyles 1.0
import UmbrageUtils 1.0
import Components 1.0
import UmbrageKit 1.0

// Right-hand panel for read/write/erase partition operations. Styled to match
// MainMenu, only Styles.* tokens.
Item {
    id: root

    property string title: ""
    property string actionText: ""
    property var partitions: []

    // "read" | "write" | "erase"
    property string operation: "read"

    readonly property bool isRead: root.operation === "read"
    readonly property bool isWrite: root.operation === "write"
    readonly property bool isErase: root.operation === "erase"

    // Output directory for reads.
    property string directory: ""

    signal backRequested
    signal chooseScatterFileRequested
    signal chooseDirectoryRequested
    signal chooseFileRequested(int index)
    signal partitionToggled(int index)
    signal actionRequested

    readonly property int checkedCount: partitionList.checkedCount
    readonly property bool canProceed: partitionList.canProceed

    readonly property var hardBrickPartitions: ["preloader", "preloader_a", "preloader_b", "pgpt", "sgpt"]
    readonly property var calibrationPartitions: ["nvram", "nvdata", "nvcfg", "protect1", "protect2", "protect_f", "protect_s", "proinfo", "persist"]

    // A hard-brick partition is checked during write or erase (read never warns).
    readonly property bool warningHardBrick: {
        if (!root.isWrite && !root.isErase)
            return false;
        var names = partitionList.checkedNames;
        for (var i = 0; i < names.length; ++i) {
            if (root.hardBrickPartitions.indexOf(String(names[i]).toLowerCase()) !== -1)
                return true;
        }
        return false;
    }

    // An NVRAM or modem calibration partition is checked during write or erase (read never warns).
    readonly property bool warningCalibration: {
        if (root.isRead)
            return false;
        var names = partitionList.checkedNames;
        for (var i = 0; i < names.length; ++i) {
            if (root.calibrationPartitions.indexOf(String(names[i]).toLowerCase()) !== -1)
                return true;
        }
        return false;
    }

    property bool warningHardBrickAcknowledged: false
    property bool warningCalibrationAcknowledged: false

    readonly property bool hasUnacknowledgedHardBrick: root.warningHardBrick && !root.warningHardBrickAcknowledged
    readonly property bool hasUnacknowledgedCalibration: root.warningCalibration && !root.warningCalibrationAcknowledged

    onOperationChanged: {
        root.warningHardBrickAcknowledged = false;
        root.warningCalibrationAcknowledged = false;
        menu.close();
    }

    onWarningHardBrickChanged: {
        if (!root.warningHardBrick)
            root.warningHardBrickAcknowledged = false;
    }

    onWarningCalibrationChanged: {
        if (!root.warningCalibration)
            root.warningCalibrationAcknowledged = false;
    }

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

            ColumnLayout {
                Layout.fillWidth: true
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

                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 48
                    }

                    UButton {
                        id: menuButton

                        visible: !root.isErase
                        Layout.preferredWidth: 48
                        Layout.preferredHeight: 48
                        Layout.alignment: Qt.AlignRight

                        iconDisplay: Button.IconOnly
                        iconPath: "qrc:/assets/more-icon.svg"
                        backgroundColor: Styles.surfaceHigh
                        radius: width / 2

                        onClicked: menu.open()

                        UPopupMenu {
                            id: menu

                            x: menuButton.width - width
                            y: menuButton.height + Styles.spacing / 2

                            width: 260

                            model: [
                                {
                                    text: qsTr("Load scatter file"),
                                    action: "scatter"
                                }
                            ]

                            onActionTriggered: function (action) {
                                if (action === "scatter")
                                    root.chooseScatterFileRequested();
                            }
                        }
                    }
                }

                WarningBlock {
                    Layout.fillWidth: true
                    visible: root.hasUnacknowledgedHardBrick || root.hasUnacknowledgedCalibration

                    title: qsTr("High level of risk")
                    description: {
                        if (root.hasUnacknowledgedHardBrick && root.hasUnacknowledgedCalibration)
                            return root.isErase ? qsTr("Selecting these partitions for erasing may permanently wipe IMEI and modem calibration data, and cause your device to become HARD BRICKED with no possibility of recovery.") : qsTr("Selecting these partitions for flashing may permanently overwrite IMEI and modem calibration data, and cause your device to become HARD BRICKED with no possibility of recovery.");
                        if (root.hasUnacknowledgedHardBrick)
                            return root.isErase ? qsTr("Selecting these partitions for erasing may cause your device to become HARD BRICKED, with no possibility of recovery.") : qsTr("Selecting these partitions for flashing may cause your device to become HARD BRICKED, with no possibility of recovery.");
                        return root.isErase ? qsTr("Erasing NVRAM or calibration partitions will permanently wipe your IMEI, MAC addresses, and modem calibration data unless you have a backup.") : qsTr("Flashing NVRAM or calibration partitions may permanently overwrite your IMEI, MAC addresses, and modem calibration data unless you have a backup.");
                    }
                    actionText: qsTr("I am sure of what I am doing")

                    onAcknowledged: {
                        if (root.warningHardBrick)
                            root.warningHardBrickAcknowledged = true;
                        if (root.warningCalibration)
                            root.warningCalibrationAcknowledged = true;
                    }
                }

                PartitionList {
                    id: partitionList

                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    partitions: root.partitions
                    showChooseFileButton: root.isWrite

                    onChooseFileRequested: function (index) {
                        root.chooseFileRequested(index);
                    }

                    onPartitionToggled: function (index) {
                        root.onToggle(index);
                        root.partitionToggled(index);
                    }
                }

                UButton {
                    visible: root.isRead
                    Layout.fillWidth: true
                    Layout.preferredHeight: 48

                    iconDisplay: Button.TextBesideIcon
                    iconPath: "qrc:/assets/choose-dir-icon.svg"
                    text: root.directory !== "" ? Utils.elideMiddle(root.directory, 40) : qsTr("Choose directory")
                    backgroundColor: Styles.surfaceHigh

                    onClicked: root.chooseDirectoryRequested()
                }

                UButton {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 48

                    iconDisplay: Button.TextBesideIcon
                    iconPath: "qrc:/assets/flash-icon.svg"
                    text: root.actionText
                    backgroundColor: Styles.surfaceHigh

                    // Write needs a file per checked partition; read and erase
                    // need at least one checked partition. Risky ones also
                    // require the warning to be acknowledged.
                    disabled: (root.isWrite ? !root.canProceed : root.checkedCount === 0) || root.hasUnacknowledgedHardBrick || root.hasUnacknowledgedCalibration

                    onClicked: root.actionRequested()
                }
            }

            Item {
                Layout.fillWidth: true
                Layout.fillHeight: true
            }
        }
    }

    // Cleared only when a risky partition gets checked, so re-toggling safe
    // ones never re-shows the warning after a confirmation.
    function onToggle(index) {
        var entry = root.partitions[index];
        if (!entry || entry.checked)
            return;

        var lower = String(entry.name).toLowerCase();
        if (root.hardBrickPartitions.indexOf(lower) !== -1)
            root.warningHardBrickAcknowledged = false;
        if (root.calibrationPartitions.indexOf(lower) !== -1)
            root.warningCalibrationAcknowledged = false;
    }
}
