import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Qt.labs.platform
import umbrage
import UmbrageStyles 1.0
import UmbrageUtils 1.0
import Components 1.0
import UmbrageKit 1.0

Page {
    id: page

    Layout.fillWidth: true
    Layout.fillHeight: true

    background: null

    // ""                               -> welcome content
    // "read"                           -> read partitions panel
    // "write"                          -> write partitions panel
    // "erase"                          -> erase partitions panel
    // "advanced_read_write_operations" -> raw address read/write stack
    // "export_template"                -> export template stack
    property string currentOperation: ""

    // Partition table from `AppState.partitionsLoaded`. Each entry:
    // { name, size, checked, file? }
    property var partitions: []

    property int pendingFileIndex: -1
    property string outputDirectory: ""

    // Queued raw address read/write/erase operations:
    // { action: "read" | "write" | "erase", startAddress, endAddress, file }
    property var readWriteOperations: []

    // { name, description, da, auth, preloader, default }
    property var versions: []
    property var selectedVersion: ({})

    // Codename, vendor, and model for the exported template. Filled from the
    // selected template in populateFromSelectedTemplate().
    property string codename: ""
    property string vendor: ""
    property string model: ""

    // Leaving a drill-down flow collapses its stack back to the root panel so
    // it starts fresh next time.
    onCurrentOperationChanged: {
        if (page.currentOperation !== "export_template" && exportStack.depth > 1)
            exportStack.pop(null);
        if (page.currentOperation !== "advanced_read_write_operations" && readWriteStack.depth > 1)
            readWriteStack.pop(null);
    }

    // Fetch the real partition table when the page becomes visible with a
    // device connected.
    onVisibleChanged: {
        if (page.visible && AppState.connected) {
            AppState.requestPartitions();
            AppState.requestGetActiveSlot();
        }
    }

    Connections {
        target: AppState
        function onPartitionsLoaded(list) {
            var entries = [];
            for (var i = 0; i < list.length; ++i) {
                entries.push({
                    name: list[i].name,
                    size: list[i].size,
                    checked: false
                });
            }
            page.partitions = entries;
        }
        // The device was physically unplugged. Close every open dialog and
        // reset the operation panel to the welcome state so nothing is left
        // half-open.
        function onDevicePresentChanged() {
            if (!AppState.device_present) {
                confirmDialog.busy = false;
                confirmDialog.close();
                operationDialog.busy = false;
                operationDialog.progress = -1;
                operationDialog.progressText = "";
                operationDialog.close();
                readWriteDialog.busy = false;
                readWriteDialog.progress = -1;
                readWriteDialog.progressText = "";
                readWriteDialog.close();
                scatterErrorDialog.close();
                fileDialog.close();
                scatterFileDialog.close();
                folderDialog.close();

                page.resetPartitions();
                exportStack.pop(null);
                readWriteStack.pop(null);
                page.currentOperation = "";
            }
        }
        // Reconnected while this page is already visible. Refresh the data that
        // onVisibleChanged only loads once.
        function onConnectedChanged() {
            if (page.visible && AppState.connected) {
                AppState.requestPartitions();
                AppState.requestGetActiveSlot();
            }
        }
        // Scatter file parsed. Apply its mapping to the partition table.
        function onScatterFileLoaded(entries) {
            page.applyScatterMapping(entries);
        }
        function onScatterFileFailed(message) {
            scatterErrorDialog.logText = message;
            scatterErrorDialog.open();
        }
    }

    RowLayout {
        anchors.fill: parent

        MainMenu {
            actions: [
                {
                    key: "unlock",
                    section: "bootloader",
                    text: "Unlock bootloader"
                },
                {
                    key: "lock",
                    section: "bootloader",
                    text: "Lock bootloader"
                },
                {
                    key: "read",
                    section: "flashing",
                    text: "Read partitions"
                },
                {
                    key: "write",
                    section: "flashing",
                    text: "Write partitions"
                },
                {
                    key: "erase",
                    section: "flashing",
                    text: "Erase partitions"
                },
                {
                    key: "advanced_read_write_operations",
                    section: "flashing",
                    text: "Advanced Read/Write"
                },
                {
                    key: "reboot_to_normal",
                    section: "reboot",
                    text: "Normal mode"
                },
                {
                    key: "reboot_to_home_screen",
                    section: "reboot",
                    text: "Home Screen mode"
                },
                {
                    key: "reboot_to_fastboot",
                    section: "reboot",
                    text: "Fastboot mode"
                },
                {
                    key: "reboot_to_meta",
                    section: "reboot",
                    text: "Meta mode"
                },
                {
                    key: "reboot_to_test",
                    section: "reboot",
                    text: "Test mode"
                },
                {
                    key: "export_template",
                    section: "other",
                    text: "Template generator"
                },
            ]

            onActionRequested: function (key) {
                if (key === "unlock" || key === "lock") {
                    confirmDialog.actionKey = key;
                    confirmDialog.title = key === "unlock" ? qsTr("Unlock the bootloader?") : qsTr("Lock the bootloader?");
                    confirmDialog.description = key === "unlock" ? qsTr("This will wipe all data on the device and void its warranty.") : qsTr("This will relock the bootloader.");
                    confirmDialog.confirmText = key === "unlock" ? qsTr("Unlock") : qsTr("Lock");
                    confirmDialog.open();
                } else {
                    page.resetPartitions();
                    if (key === "export_template")
                        page.populateFromSelectedTemplate();
                    page.currentOperation = key;
                }

                if (key == "reboot_to_normal" || key == "reboot_to_home_screen" || key == "reboot_to_fastboot" || key == "reboot_to_meta" || key == "reboot_to_test") {
                    var modes = {
                        "reboot_to_normal": "Normal",
                        "reboot_to_home_screen": "Home Screen",
                        "reboot_to_fastboot": "Fastboot",
                        "reboot_to_meta": "META",
                        "reboot_to_test": "TEST"
                    };

                    confirmDialog.actionKey = key;
                    confirmDialog.title = qsTr("Reboot to " + modes[key] + " mode?");
                    confirmDialog.description = qsTr("The device will be <b>FULLY REBOOTED</b> to %1 mode and may <b>STOP RESPONDING</b> to commands from Umbrage.").arg(modes[key]);
                    confirmDialog.confirmText = qsTr("Reboot");
                    confirmDialog.open();
                }
            }

            onSlotSwitchRequested: {
                var target = AppState.active_slot === "A" ? "B" : "A";
                confirmDialog.actionKey = "switch_slots";
                confirmDialog.pendingSlot = target;
                confirmDialog.title = qsTr("Switch to slot " + target + "?");
                confirmDialog.description = qsTr("The device will switch the active slot to <b>%1</b>." + "<p>Before switching, ensure the <b>%1</b> slot has:<br>" + "ㅤ• A working <b>preloader</b><br>" + "ㅤ• lk contains a <b>valid signature</b> and <b>version</b></p><br>" + "⚠️ Otherwise, the device may end up in a <b>HARD BRICK</b> state!").arg(target);
                confirmDialog.confirmText = qsTr("Switch");
                confirmDialog.open();
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true

            // Welcome content.
            ColumnLayout {
                visible: page.currentOperation === ""

                Layout.fillWidth: true
                Layout.fillHeight: true

                ColumnLayout {
                    Text {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        wrapMode: Text.WordWrap
                        font.pixelSize: 62
                        font.weight: 300
                        color: Styles.surfaceAlt
                        text: qsTr("＼(＾O＾)／")
                    }

                    Text {
                        Layout.fillWidth: true
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        wrapMode: Text.WordWrap
                        font.pixelSize: 22
                        font.weight: 400
                        color: Styles.surfaceAlt
                        text: qsTr("Hi! What are we working on today?")
                    }
                }
            }

            // Operation panel (read / write / erase partitions).
            OperationPanel {
                id: operationPanel

                visible: page.currentOperation === "read" || page.currentOperation === "write" || page.currentOperation === "erase"

                Layout.fillWidth: true
                Layout.fillHeight: true

                title: page.currentOperation === "read" ? qsTr("Read partitions") : page.currentOperation === "write" ? qsTr("Write partitions") : qsTr("Erase partitions")
                actionText: page.currentOperation === "read" ? qsTr("Read partitions") : page.currentOperation === "write" ? qsTr("Write partitions") : qsTr("Erase partitions")
                partitions: page.partitions
                operation: page.currentOperation
                directory: page.outputDirectory

                onBackRequested: page.currentOperation = ""
                onChooseScatterFileRequested: {
                    page.chooseScatterFile();
                }
                onChooseDirectoryRequested: {
                    page.openDirectoryDialog();
                }
                onChooseFileRequested: function (index) {
                    page.chooseFileForPartition(index);
                }
                onPartitionToggled: function (index) {
                    page.togglePartition(index);
                }
                onActionRequested: page.openOperationDialog()
            }

            StackView {
                id: readWriteStack

                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: page.currentOperation == "advanced_read_write_operations"
                clip: true

                initialItem: readWriteOperationsComponent

                Component {
                    id: readWriteOperationsComponent

                    ReadWriteOperationsPanel {
                        operations: page.readWriteOperations

                        onBackRequested: page.currentOperation = ""
                        onAddOperationRequested: page.addReadWriteOperation()
                        onEditOperationRequested: function (index) {
                            page.editReadWriteOperation(index);
                        }
                        onRemoveOperationRequested: function (index) {
                            page.removeReadWriteOperation(index);
                        }
                        onRunRequested: page.openReadWriteDialog()
                    }
                }

                Component {
                    id: addReadWriteOperationComponent

                    AddReadWriteOperationPanel {
                        onBackRequested: readWriteStack.pop()
                        onOperationSaved: function (operation, editingIndex) {
                            page.saveReadWriteOperation(operation, editingIndex);
                        }
                    }
                }
            }

            StackView {
                id: exportStack

                Layout.fillWidth: true
                Layout.fillHeight: true
                visible: page.currentOperation == "export_template"
                clip: true

                initialItem: exportTemplateComponent

                Component {
                    id: exportTemplateComponent

                    ExportTemplatePanel {
                        versions: page.versions
                        codename: page.codename
                        vendor: page.vendor
                        model: page.model

                        onBackRequested: page.currentOperation = ""
                        onAddVersionRequested: page.addVersion()
                        onRemoveVersionRequested: function (index) {
                            page.removeVersion(index);
                        }
                        onVersionSelected: function (index) {
                            page.selectedVersion = page.versions[index];
                            exportStack.push(exportVersionComponent);
                        }
                        onTemplateImported: function (imported) {
                            page.applyImportedTemplate(imported);
                        }
                        onVersionFromFilesRequested: function (classified) {
                            page.addVersionWithFiles(classified);
                        }
                    }
                }

                Component {
                    id: exportVersionComponent

                    ExportTemplateVersionPanel {
                        version: page.selectedVersion

                        onBackRequested: {
                            // Re-assign a fresh array so the version list
                            // bindings re-evaluate the edited entries.
                            page.versions = page.versions.slice();
                            exportStack.pop();
                        }
                    }
                }
            }
        }
    }

    function chooseFileForPartition(index) {
        page.pendingFileIndex = index;
        fileDialog.open();
    }

    function chooseScatterFile() {
        scatterFileDialog.open();
    }

    // Parses the picked scatter file and applies its entries to the partition
    // table. Matching partitions get checked and their file path set so they
    // can be written.
    function loadScatterFile(path) {
        AppState.loadScatterFile(path);
    }

    function openDirectoryDialog() {
        folderDialog.open();
    }

    function setPartitionFile(index, path) {
        page.partitions = Utils.updateAt(page.partitions, index, function (entry) {
            entry.file = path;
        });
    }

    function togglePartition(index) {
        page.partitions = Utils.updateAt(page.partitions, index, function (entry) {
            entry.checked = !entry.checked;
        });
    }

    // Opens the form to create a new raw address read/write operation.
    function addReadWriteOperation() {
        readWriteStack.push(addReadWriteOperationComponent);
    }

    // Opens the form pre-filled with the queued operation at `index`.
    function editReadWriteOperation(index) {
        var op = page.readWriteOperations[index];
        if (!op)
            return;
        readWriteStack.push(addReadWriteOperationComponent, {
            editingIndex: index,
            startAddress: op.startAddress || "",
            endAddress: op.endAddress || "",
            action: op.action || "read",
            filePath: op.file || ""
        });
    }

    // Appends a new operation or replaces the entry at `editingIndex`, then
    // returns to the operations list.
    function saveReadWriteOperation(operation, editingIndex) {
        if (editingIndex >= 0 && editingIndex < page.readWriteOperations.length) {
            var updated = page.readWriteOperations.slice();
            updated[editingIndex] = operation;
            page.readWriteOperations = updated;
        } else {
            page.readWriteOperations = page.readWriteOperations.concat([operation]);
        }
        readWriteStack.pop();
    }

    // Removes the queued operation at `index`.
    function removeReadWriteOperation(index) {
        page.readWriteOperations = page.readWriteOperations.filter(function (entry, i) {
            return i !== index;
        });
    }

    function escapeHtml(text) {
        return String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    }

    function openReadWriteDialog() {
        var ops = page.readWriteOperations;
        if (ops.length === 0)
            return;

        var hasWrite = false;
        var hasErase = false;
        var lines = [];
        for (var i = 0; i < ops.length; ++i) {
            var op = ops[i];
            if (op.action === "erase") {
                hasErase = true;
                lines.push("ㅤ• <b>ERASE</b> " + page.escapeHtml(op.startAddress) + " - " + page.escapeHtml(op.endAddress));
                continue;
            }
            var isWrite = op.action === "write";
            if (isWrite)
                hasWrite = true;
            var tag = isWrite ? "WRITE" : "READ";
            var arrow = isWrite ? "←" : "→";
            var fileName = page.escapeHtml(Utils.baseName(Utils.stripFileScheme(op.file || "")));
            lines.push("ㅤ• <b>" + tag + "</b> " + page.escapeHtml(op.startAddress) + " - " + page.escapeHtml(op.endAddress) + " " + arrow + " " + fileName);
        }

        var description = qsTr("The following %1 raw flash operation(s) will be executed:<p>%2</p>").arg(ops.length).arg(lines.join("<br>"));
        if (hasWrite && hasErase)
            description += qsTr("<br>⚠️ Writing or erasing raw flash addresses can <b>permanently corrupt</b> or <b>HARD BRICK</b> the device if the addresses or files are incorrect!");
        else if (hasWrite)
            description += qsTr("<br>⚠️ Writing to raw flash addresses can <b>permanently corrupt</b> or <b>HARD BRICK</b> the device if the addresses or files are incorrect!");
        else if (hasErase)
            description += qsTr("<br>⚠️ Erasing raw flash addresses can <b>permanently corrupt</b> or <b>HARD BRICK</b> the device if the addresses are incorrect!");

        readWriteDialog.title = qsTr("Run raw operations?");
        readWriteDialog.description = description;
        readWriteDialog.confirmText = qsTr("Run operations");
        readWriteDialog.confirm = false;
        readWriteDialog.busy = false;
        readWriteDialog.logText = "";
        readWriteDialog.progress = -1;
        readWriteDialog.progressText = "";
        readWriteDialog.open();
    }

    // Appends a blank template version and opens it for editing.
    function addVersion() {
        page.addVersionWithFiles(null);
    }

    // Appends a template version pre-filled from classified dropped files
    // (or blank when `classified` is null) and opens it for editing.
    function addVersionWithFiles(classified) {
        var entry = {
            name: "",
            description: "",
            da: {
                path: classified && classified.da ? classified.da : "",
                name: "",
                sha256: ""
            },
            auth: {
                path: classified && classified.auth ? classified.auth : "",
                name: "",
                sha256: ""
            },
            preloader: {
                path: classified && classified.preloader ? classified.preloader : "",
                name: "",
                sha256: ""
            },
            default: page.versions.length === 0 && classified !== null
        };
        page.versions = page.versions.concat([entry]);
        page.selectedVersion = entry;
        exportStack.push(exportVersionComponent);
    }

    // Populates the export form from a dropped `meta.yml` template.
    function applyImportedTemplate(imported) {
        if (!imported)
            return;
        page.codename = imported.codename || "";
        page.vendor = imported.vendor || "";
        page.model = imported.model || "";
        var list = imported.versions || [];
        page.versions = list.map(function (v) {
            return {
                name: v.name || "",
                description: v.description || "",
                da: page.importedFileSlot(v.da),
                auth: page.importedFileSlot(v.auth),
                preloader: page.importedFileSlot(v.preloader),
                default: !!v.default
            };
        });
    }

    function importedFileSlot(slot) {
        if (!slot)
            return {
                path: "",
                name: "",
                sha256: ""
            };
        return {
            path: slot.path || "",
            name: slot.name || "",
            sha256: slot.sha256 || ""
        };
    }

    // Removes the version at `index` and re-assigns a fresh array so the
    // version list bindings re-evaluate.
    function removeVersion(index) {
        page.versions = page.versions.filter(function (entry, i) {
            return i !== index;
        });
    }

    // Fills the export fields from the template picked in the templates flow.
    // Looks the device up in AppState.repo and copies its versions into the
    // { name, description, da, auth, preloader, default } entries the panel
    // renders. Files carry the repo name + checksum so the export can reuse
    // them without reading local files, which only exist for the version the
    // user downloaded.
    function populateFromSelectedTemplate() {
        if (AppState.selected_codename === "")
            return;

        var repo = AppState.repo;
        var device = repo.devices[AppState.selected_codename];
        if (device === undefined)
            return;

        page.codename = AppState.selected_codename;
        page.vendor = device.vendor;
        page.model = device.model;

        page.versions = device.versions.map(function (version) {
            var files = version.files || {};
            return {
                name: version.name,
                description: version.description,
                da: page.templateFile(files.da),
                auth: page.templateFile(files.auth),
                preloader: page.templateFile(files.preloader),
                default: !!version.default
            };
        });
    }

    // Turns a repo file entry into a slot the chooser/export understand.
    function templateFile(repoFile) {
        if (!repoFile)
            return {
                path: "",
                name: "",
                sha256: ""
            };
        return {
            path: "",
            name: repoFile.name || "",
            sha256: repoFile.sha256 || ""
        };
    }

    // Applies a parsed scatter file's entries to the partition table. Entries
    // match by exact name. Downloadable matches get checked and their file path
    // set.
    function applyScatterMapping(entries) {
        var nameToEntry = {};
        for (var i = 0; i < entries.length; ++i)
            nameToEntry[entries[i].name] = entries[i];

        page.partitions = page.partitions.map(function (partition) {
            var copy = JSON.parse(JSON.stringify(partition));
            var scatter = nameToEntry[partition.name];
            if (scatter === undefined)
                return copy;
            copy.checked = scatter.download;
            if (scatter.file && scatter.file !== "")
                copy.file = scatter.file;
            else
                delete copy.file;
            return copy;
        });
    }

    // Uncheck everything, clear files, reset the output directory.
    function resetPartitions() {
        page.partitions = page.partitions.map(function (entry) {
            var copy = JSON.parse(JSON.stringify(entry));
            copy.checked = false;
            delete copy.file;
            return copy;
        });
        page.outputDirectory = "";
    }

    function openOperationDialog() {
        var op = page.currentOperation;
        operationDialog.title = op === "read" ? qsTr("Read partitions") : op === "write" ? qsTr("Write partitions") : qsTr("Erase partitions");
        operationDialog.description = "";
        operationDialog.confirmText = op === "read" ? qsTr("Read") : op === "write" ? qsTr("Write") : qsTr("Erase");
        operationDialog.confirm = false;
        operationDialog.busy = false;
        operationDialog.logText = "";
        operationDialog.progress = -1;
        operationDialog.progressText = "";
        operationDialog.open();
    }

    // Shared confirmation dialog for unlock / lock bootloader.
    ModalDialog {
        id: confirmDialog

        property string actionKey: ""
        property string pendingSlot: ""

        // No percentage is available for the seccfg write, so show a spinner.
        showSpinner: confirmDialog.busy

        // The seccfg write is one penumbra call with no interrupt, so hide Cancel
        // while it runs.
        showCancel: !confirmDialog.busy

        onConfirmed: {
            confirmDialog.busy = true;

            if (actionKey === "unlock") {
                confirmDialog.logText += "Unlocking bootloader…\n";
                AppState.unlockBootloader();
            }

            if (actionKey === "lock") {
                confirmDialog.logText += "Locking bootloader…\n";
                AppState.lockBootloader();
            }

            if (actionKey === "reboot_to_normal") {
                confirmDialog.logText += "Reboot to normal mode…\n";
                AppState.rebootToMode("normal");
            }

            if (actionKey === "reboot_to_home_screen") {
                confirmDialog.logText += "Reboot to home screen mode…\n";
                AppState.rebootToMode("home_screen");
            }

            if (actionKey === "reboot_to_fastboot") {
                confirmDialog.logText += "Reboot to fastboot mode…\n";
                AppState.rebootToMode("fastboot");
            }

            if (actionKey === "reboot_to_meta") {
                confirmDialog.logText += "Reboot to META mode…\n";
                AppState.rebootToMode("meta");
            }

            if (actionKey === "reboot_to_test") {
                confirmDialog.logText += "Reboot to TEST mode…\n";
                AppState.rebootToMode("test");
            }

            if (actionKey === "switch_slots") {
                confirmDialog.logText += qsTr("Switching active slot to %1…").arg(confirmDialog.pendingSlot);
                AppState.requestSetActiveSlot(confirmDialog.pendingSlot);
            }
        }

        // Stream operation progress into the dialog's log panel.
        Connections {
            target: AppState
            function onActionProgress(message) {
                confirmDialog.logText += message + "\n";
            }
            function onBootloaderLockFinished(success, message) {
                confirmDialog.busy = false;
                if (success) {
                    confirmDialog.confirmEnabled = false;
                    confirmDialog.logText += qsTr("Done. Reboot the device to apply changes.\n");
                } else {
                    confirmDialog.logText += qsTr("Operation failed: %1\n").arg(message);
                }
            }
            function onRebootToModeFinished(success, message) {
                confirmDialog.busy = false;
                if (success) {
                    confirmDialog.confirmEnabled = false;
                    confirmDialog.logText += qsTr("Done. The device is rebooting.\n");
                } else {
                    confirmDialog.logText += qsTr("Operation failed: %1\n").arg(message);
                }
            }
            function onSlotSwitchFinished(success, message) {
                confirmDialog.busy = false;
                if (success) {
                    confirmDialog.confirmEnabled = false;
                    confirmDialog.logText += qsTr("Done. The active slot has been switched to %1\n").arg(AppState.active_slot);
                } else {
                    confirmDialog.logText += qsTr("Operation failed: %1\n").arg(message);
                }
            }
        }
    }

    // Confirmation dialog for read / write / erase.
    ModalDialog {
        id: operationDialog

        // The transfer can't be interrupted mid-flight, so Cancel is hidden
        // while it runs.
        showCancel: !operationDialog.busy
        cancelText: operationDialog.confirm && !operationDialog.busy ? qsTr("Close") : qsTr("Cancel")

        onConfirmed: {
            var op = page.currentOperation;
            var verb = op === "read" ? qsTr("Reading ") : op === "write" ? qsTr("Writing ") : qsTr("Erasing ");
            var log = verb + operationPanel.checkedCount + qsTr(" partitions…\n");
            if (op === "read" && page.outputDirectory !== "")
                log += qsTr("To: %1\n").arg(page.outputDirectory);

            operationDialog.logText = log;
            operationDialog.busy = true;
            operationDialog.progress = 0;
            operationDialog.progressText = "";

            // Build the JSON payload of checked partitions; writes carry the
            // file path, reads and erases only use the names.
            var selected = [];
            for (var i = 0; i < page.partitions.length; ++i) {
                var entry = page.partitions[i];
                if (!entry.checked)
                    continue;
                selected.push({
                    name: entry.name,
                    file: entry.file ? entry.file : ""
                });
            }

            if (op === "read") {
                AppState.readPartitions(selected, page.outputDirectory);
            } else if (op === "write") {
                AppState.writePartitions(selected);
            } else if (op === "erase") {
                AppState.erasePartitions(selected);
            }
        }

        // Stream operation progress and completion into the dialog's log panel.
        Connections {
            target: AppState
            function onPartitionProgress(message, percent) {
                operationDialog.progress = percent / 100;
                operationDialog.progressText = message;
                operationDialog.logText += message + "\n";
            }
            function onPartitionLog(message) {
                operationDialog.logText += message + "\n";
            }
            function onPartitionFinished(success, message) {
                operationDialog.busy = false;
                operationDialog.progress = success ? 1 : -1;
                operationDialog.progressText = message;
                operationDialog.logText += message + "\n";
                if (success)
                    operationDialog.confirmEnabled = false;
            }
        }
    }

    // Confirmation and progress dialog for raw address read/write operations.
    ModalDialog {
        id: readWriteDialog

        // The transfer can't be interrupted mid-flight, so Cancel is hidden
        // while it runs.
        showCancel: !readWriteDialog.busy
        cancelText: readWriteDialog.confirm && !readWriteDialog.busy ? qsTr("Close") : qsTr("Cancel")

        onConfirmed: {
            readWriteDialog.busy = true;
            readWriteDialog.progress = 0;
            readWriteDialog.progressText = "";
            readWriteDialog.logText = qsTr("Running %1 raw operation(s)…\n").arg(page.readWriteOperations.length);
            AppState.runReadWriteOperations(page.readWriteOperations);
        }

        // Stream raw transfer progress and completion into the dialog's log panel.
        Connections {
            target: AppState
            function onReadWriteProgress(message, percent) {
                readWriteDialog.progress = percent / 100;
                readWriteDialog.progressText = message;
                readWriteDialog.logText += message + "\n";
            }
            function onReadWriteLog(message) {
                readWriteDialog.logText += message + "\n";
            }
            function onReadWriteFinished(success, message) {
                readWriteDialog.busy = false;
                readWriteDialog.progress = success ? 1 : -1;
                readWriteDialog.progressText = message;
                readWriteDialog.logText += message + "\n";
                if (success)
                    readWriteDialog.confirmEnabled = false;
            }
        }
    }

    // File picker for a partition row's "Choose file" button.
    FileDialog {
        id: fileDialog

        title: qsTr("Choose file")
        fileMode: FileDialog.OpenFile

        onAccepted: {
            if (page.pendingFileIndex >= 0 && page.pendingFileIndex < page.partitions.length) {
                page.setPartitionFile(page.pendingFileIndex, fileDialog.file.toString());
            }
            page.pendingFileIndex = -1;
        }
    }

    // File picker for the scatter file.
    FileDialog {
        id: scatterFileDialog

        title: qsTr("Choose scatter file")
        fileMode: FileDialog.OpenFile
        nameFilters: [qsTr("Scatter files (*.txt *.xml)"), qsTr("All files (*)")]

        onAccepted: {
            page.loadScatterFile(scatterFileDialog.file.toString());
        }
    }

    // Error dialog for a scatter file that failed to parse.
    ModalDialog {
        id: scatterErrorDialog

        title: qsTr("Invalid scatter file")
        description: qsTr("The selected file could not be loaded.")
        showLog: true
        showSpinner: false
        showConfirm: true
        showCancel: false
        confirmText: qsTr("Close")
        logText: ""

        onConfirmed: scatterErrorDialog.close()
    }

    // Directory picker for the "Choose directory" button (read operation).
    FolderDialog {
        id: folderDialog

        title: qsTr("Choose directory")

        onAccepted: {
            page.outputDirectory = folderDialog.folder.toString();
        }
    }
}
