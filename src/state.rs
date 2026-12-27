use std::env;
use std::sync::atomic::{AtomicBool, AtomicI32};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use qtbridge::{qobject, QmlObject};
use umbrage::connection::{AutoReconnectAction, ReconnectContext};

use crate::callbacks;
use crate::callbacks::device::DeviceCommand;
use crate::icon_bridge;
use crate::logs;

// Keep in sync with the page constants in Main.qml.
#[repr(u8)]
#[allow(dead_code)]
pub enum Page {
    Steps = 0,
    WaitConnection = 1,
    Main = 2,
    Templates = 3,
    Setup = 4,
}

pub struct AppState {
    pub(crate) app_version: String,
    pub(crate) page: u8,
    pub(crate) skip_conn_page: bool,
    pub(crate) da_file: String,
    pub(crate) auth_file: String,
    pub(crate) preloader_file: String,
    pub(crate) logs: Vec<String>,
    pub(crate) verbose_logs: bool,
    pub(crate) repo: serde_json::Value,
    pub(crate) connected: bool,
    pub(crate) device_present: bool,
    pub(crate) connecting: bool,
    pub(crate) chip_name: String,
    pub(crate) chip_platform: String,
    pub(crate) device_name: String,
    pub(crate) selected_codename: String,
    pub(crate) connection_error: String,
    pub(crate) connection_error_hint: String,
    pub(crate) connection_requires_reboot: bool,
    pub(crate) connect_generation: Arc<AtomicI32>,
    pub(crate) device_tx: Arc<Mutex<Option<Sender<DeviceCommand>>>>,
    pub(crate) need_setup: bool,
    pub(crate) missing_setup: String,
    pub(crate) setup_error: String,
    pub(crate) setup_hint: String,
    pub(crate) setup_command: String,
    pub(crate) setup_installing: bool,
    pub(crate) templates_cancel: Arc<AtomicBool>,
    pub(crate) active_slot: String,
}

#[qobject(Singleton, ConvertToCamelCase)]
impl AppState {
    qproperty!("app_version", Member = app_version, Constant);
    qproperty!("page", Member = page, Notify = page_changed);
    qproperty!(
        "skip_conn_page",
        Member = skip_conn_page,
        Notify = skip_conn_page_changed
    );
    qproperty!("da_file", Member = da_file, Notify = da_file_changed);
    qproperty!("auth_file", Member = auth_file, Notify = auth_file_changed);
    qproperty!(
        "preloader_file",
        Member = preloader_file,
        Notify = preloader_file_changed
    );
    qproperty!("logs", Member = logs, Notify = logs_changed);
    qproperty!(
        "verbose_logs",
        Member = verbose_logs,
        Notify = verbose_logs_changed
    );
    qproperty!("repo", Member = repo, Notify = repo_changed);
    qproperty!("connected", Member = connected, Notify = connected_changed);
    qproperty!(
        "device_present",
        Member = device_present,
        Notify = device_present_changed
    );
    qproperty!(
        "connecting",
        Member = connecting,
        Notify = connecting_changed
    );
    qproperty!("chip_name", Member = chip_name, Notify = chip_name_changed);
    qproperty!(
        "device_name",
        Member = device_name,
        Notify = device_name_changed
    );
    qproperty!(
        "selected_codename",
        Member = selected_codename,
        Notify = selected_codename_changed
    );
    qproperty!(
        "connection_error",
        Member = connection_error,
        Notify = connection_error_changed
    );
    qproperty!(
        "connection_error_hint",
        Member = connection_error_hint,
        Notify = connection_error_hint_changed
    );
    qproperty!(
        "connection_requires_reboot",
        Member = connection_requires_reboot,
        Notify = connection_requires_reboot_changed
    );
    qproperty!(
        "need_setup",
        Member = need_setup,
        Notify = need_setup_changed
    );
    qproperty!(
        "missing_setup",
        Member = missing_setup,
        Notify = missing_setup_changed
    );
    qproperty!(
        "setup_error",
        Member = setup_error,
        Notify = setup_error_changed
    );
    qproperty!(
        "setup_hint",
        Member = setup_hint,
        Notify = setup_hint_changed
    );
    qproperty!(
        "setup_command",
        Member = setup_command,
        Notify = setup_command_changed
    );
    qproperty!(
        "setup_installing",
        Member = setup_installing,
        Notify = setup_installing_changed
    );

    qproperty!(
        "active_slot",
        Member = active_slot,
        Notify = active_slot_changed
    );

    #[qsignal]
    pub(crate) fn page_changed(&mut self);

    #[qsignal]
    pub(crate) fn skip_conn_page_changed(&mut self);

    #[qsignal]
    pub(crate) fn da_file_changed(&mut self);

    #[qsignal]
    pub(crate) fn auth_file_changed(&mut self);

    #[qsignal]
    pub(crate) fn preloader_file_changed(&mut self);

    #[qsignal]
    pub(crate) fn logs_changed(&mut self);

    #[qsignal]
    pub(crate) fn logs_appended(&mut self, lines: Vec<String>);

    #[qsignal]
    pub(crate) fn logs_cleared(&mut self);

    #[qsignal]
    pub(crate) fn verbose_logs_changed(&mut self);

    #[qsignal]
    pub(crate) fn repo_changed(&mut self);

    #[qsignal]
    pub(crate) fn connected_changed(&mut self);

    #[qsignal]
    pub(crate) fn device_present_changed(&mut self);

    #[qsignal]
    pub(crate) fn connecting_changed(&mut self);

    #[qsignal]
    pub(crate) fn chip_name_changed(&mut self);

    #[qsignal]
    pub(crate) fn device_name_changed(&mut self);

    #[qsignal]
    pub(crate) fn selected_codename_changed(&mut self);

    #[qsignal]
    pub(crate) fn connection_error_changed(&mut self);

    #[qsignal]
    pub(crate) fn connection_error_hint_changed(&mut self);

    #[qsignal]
    pub(crate) fn connection_requires_reboot_changed(&mut self);

    #[qsignal]
    pub(crate) fn need_setup_changed(&mut self);

    #[qsignal]
    pub(crate) fn missing_setup_changed(&mut self);

    #[qsignal]
    pub(crate) fn setup_error_changed(&mut self);

    #[qsignal]
    pub(crate) fn setup_hint_changed(&mut self);

    #[qsignal]
    pub(crate) fn setup_command_changed(&mut self);

    #[qsignal]
    pub(crate) fn setup_installing_changed(&mut self);

    #[qsignal]
    pub(crate) fn template_files_ready(&mut self);

    #[qsignal]
    pub(crate) fn template_files_failed(&mut self);

    #[qsignal]
    pub(crate) fn templates_failed(&mut self, message: String);

    #[qsignal]
    pub(crate) fn templates_load_cancelled(&mut self);

    #[qsignal]
    pub(crate) fn template_files_cancelled(&mut self);

    #[qsignal]
    pub(crate) fn template_progress(&mut self, message: String, percent: i32);

    #[qsignal]
    pub(crate) fn export_finished(&mut self, success: bool, message: String);

    #[qsignal]
    pub(crate) fn template_imported(&mut self, template: serde_json::Value);

    #[qsignal]
    pub(crate) fn template_import_failed(&mut self, message: String);

    #[qsignal]
    pub(crate) fn template_files_classified(&mut self, result: serde_json::Value);

    #[qsignal]
    pub(crate) fn bootloader_lock_finished(&mut self, success: bool, message: String);

    #[qsignal]
    pub(crate) fn action_progress(&mut self, message: String);

    #[qsignal]
    pub(crate) fn reboot_to_mode_finished(&mut self, success: bool, message: String);

    #[qsignal]
    pub(crate) fn slot_switch_finished(&mut self, success: bool, message: String);

    #[qsignal]
    pub(crate) fn partition_progress(&mut self, message: String, percent: i32);

    #[qsignal]
    pub(crate) fn partition_log(&mut self, message: String);

    #[qsignal]
    pub(crate) fn partition_finished(&mut self, success: bool, message: String);

    #[qsignal]
    pub(crate) fn read_write_progress(&mut self, message: String, percent: i32);

    #[qsignal]
    pub(crate) fn read_write_log(&mut self, message: String);

    #[qsignal]
    pub(crate) fn read_write_finished(&mut self, success: bool, message: String);

    #[qsignal]
    pub(crate) fn partitions_loaded(&mut self, partitions: Vec<serde_json::Value>);

    #[qsignal]
    pub(crate) fn scatter_file_loaded(&mut self, entries: Vec<serde_json::Value>);

    #[qsignal]
    pub(crate) fn scatter_file_failed(&mut self, message: String);

    #[qsignal]
    pub(crate) fn active_slot_changed(&mut self);

    #[qslot]
    fn request_get_templates(&mut self) {
        callbacks::templates::request_get_templates(self);
    }

    #[qslot]
    fn templates_ready(&mut self, repo: serde_json::Value) {
        callbacks::templates::templates_ready(self, repo);
    }

    #[qslot]
    fn templates_fetch_failed(&mut self, message: String) {
        callbacks::templates::templates_fetch_failed(self, message);
    }

    #[qslot]
    fn templates_fetch_cancelled(&mut self) {
        callbacks::templates::templates_fetch_cancelled(self);
    }

    #[qslot]
    fn template_download_cancelled(&mut self) {
        callbacks::templates::template_download_cancelled(self);
    }

    #[qslot]
    fn template_download_progress(&mut self, message: String, percent: i32) {
        callbacks::templates::template_download_progress(self, message, percent);
    }

    #[qslot]
    fn cancel_templates_loading(&mut self) {
        callbacks::templates::cancel_loading(self);
    }

    #[qslot]
    fn download_template_files(&mut self, files: serde_json::Value) {
        callbacks::templates::download_template_files(self, files);
    }

    #[qslot]
    fn apply_downloaded_files(&mut self, da: String, auth: String, preloader: String) {
        callbacks::templates::apply_downloaded_files(self, da, auth, preloader);
    }

    #[qslot]
    fn template_download_failed(&mut self) {
        callbacks::templates::template_download_failed(self);
    }

    #[qslot]
    fn export_template(&mut self, payload: serde_json::Value, dest: String) {
        callbacks::export::export_template(self, payload, dest);
    }

    #[qslot]
    fn export_result(&mut self, success: bool, message: String) {
        callbacks::export::export_result(self, success, message);
    }

    #[qslot]
    fn import_template_file(&mut self, path: String) {
        callbacks::export::import_template_file(self, path);
    }

    #[qslot]
    fn template_import_result(
        &mut self,
        success: bool,
        template: serde_json::Value,
        error: String,
    ) {
        callbacks::export::template_import_result(self, success, template, error);
    }

    #[qslot]
    fn classify_template_files(&mut self, paths: serde_json::Value) {
        callbacks::export::classify_template_files(self, paths);
    }

    #[qslot]
    fn template_files_classified_result(&mut self, result: serde_json::Value) {
        callbacks::export::template_files_classified_result(self, result);
    }

    #[qslot]
    fn connect_device(&mut self) {
        callbacks::device::connect_device(self);
    }

    #[qslot]
    fn start_device_watch(&mut self) {
        callbacks::device::start_device_watch(self);
    }

    #[qslot]
    pub(crate) fn device_presence_changed(&mut self, present: bool) {
        if self.device_present != present {
            self.device_present = present;
            self.device_present_changed();
            self.append_log(format!("Device presence: {present}"));
        }

        // The watch thread confirms absence after several polls, so this is a
        // real unplug, not a re-enumeration blip.
        if !present && self.connected {
            callbacks::device::on_device_unplugged(self);
            return;
        }

        let action = umbrage::connection::decide_auto_reconnect(ReconnectContext {
            device_present: present,
            connected: self.connected,
            connecting: self.connecting,
            on_main_page: self.page == Page::Main as u8,
            requires_hard_reboot: self.connection_requires_reboot,
        });

        match action {
            AutoReconnectAction::Reconnect => {
                self.append_log("Device re-detected, reconnecting".to_string());
                callbacks::device::connect_device(self);
            }
            AutoReconnectAction::SkipHardRebootRequired => {
                self.append_log(
                    "Device detected, skipping automatic reconnection (hard reboot required)"
                        .to_string(),
                );
            }
            AutoReconnectAction::Ignore => {}
        }
    }

    #[qslot]
    pub(crate) fn append_log(&mut self, message: String) {
        callbacks::device::append_log(self, message);
    }

    #[qslot]
    fn init_log_sink(&mut self) {
        let pending = logs::attach_invoker(self.get_qml_method_invoker());
        self.push_raw_logs(pending);
    }

    #[qslot]
    fn append_raw_logs(&mut self, lines: Vec<String>) {
        self.push_raw_logs(lines);
        logs::mark_flush_complete();
    }

    #[qslot]
    fn clear_logs(&mut self) {
        if !self.logs.is_empty() {
            self.logs.clear();
            self.logs_cleared();
            self.logs_changed();
        }
    }

    #[qslot]
    fn copy_logs(&mut self) {
        let text = self.logs.join("\n");
        icon_bridge::set_clipboard_text(&text);
    }

    #[qslot]
    fn set_verbose_logs(&mut self, enabled: bool) {
        if self.verbose_logs == enabled {
            return;
        }
        self.verbose_logs = enabled;
        logs::set_verbose(enabled);
        self.verbose_logs_changed();
    }

    #[qslot]
    #[allow(clippy::too_many_arguments)]
    fn connection_finished(
        &mut self,
        generation: i32,
        success: bool,
        message: String,
        hint: String,
        requires_reboot: bool,
        chip_name: String,
        chip_platform: String,
    ) {
        callbacks::device::connection_finished(
            self,
            generation,
            success,
            message,
            hint,
            requires_reboot,
            chip_name,
            chip_platform,
        );
    }

    #[qslot]
    fn disconnect_device(&mut self) {
        callbacks::device::disconnect_device(self);
    }

    #[qslot]
    fn unlock_bootloader(&mut self) {
        callbacks::device::set_bootloader_lock(self, true);
    }

    #[qslot]
    fn lock_bootloader(&mut self) {
        callbacks::device::set_bootloader_lock(self, false);
    }

    #[qslot]
    fn read_partitions(&mut self, partitions: serde_json::Value, directory: String) {
        callbacks::device::read_partitions(self, partitions, directory);
    }

    #[qslot]
    fn write_partitions(&mut self, partitions: serde_json::Value) {
        callbacks::device::write_partitions(self, partitions);
    }

    #[qslot]
    fn erase_partitions(&mut self, partitions: serde_json::Value) {
        callbacks::device::erase_partitions(self, partitions);
    }

    #[qslot]
    fn run_read_write_operations(&mut self, operations: serde_json::Value) {
        callbacks::device::run_read_write_operations(self, operations);
    }

    #[qslot]
    fn request_partitions(&mut self) {
        callbacks::device::request_partitions(self);
    }

    #[qslot]
    fn load_scatter_file(&mut self, path: String) {
        callbacks::scatter::load_scatter_file(self, path);
    }

    #[qslot]
    fn setup_can_auto_install(&mut self) -> bool {
        callbacks::setup::can_auto_install()
    }

    #[qslot]
    fn refresh_setup(&mut self) {
        callbacks::setup::refresh(self);
    }

    #[qslot]
    fn install_missing(&mut self) {
        callbacks::setup::install(self);
    }

    #[qslot]
    fn setup_install_finished(&mut self, success: bool, message: String) {
        callbacks::setup::install_finished(self, success, message);
    }

    #[qslot]
    fn reboot_to_mode(&mut self, mode: String) {
        let mode = match mode.as_str() {
            "normal" => penumbra_mtk::BootMode::Normal,
            "home_screen" => penumbra_mtk::BootMode::HomeScreen,
            "fastboot" => penumbra_mtk::BootMode::Fastboot,
            "test" => penumbra_mtk::BootMode::Test,
            "meta" => penumbra_mtk::BootMode::Meta,
            _ => panic!("unknown boot mode: {mode}"),
        };

        callbacks::device::reboot_to_mode(self, mode);
    }

    #[qslot]
    fn request_get_active_slot(&mut self) {
        callbacks::device::get_active_slot(self);
    }

    #[qslot]
    fn request_set_active_slot(&mut self, slot: String) {
        let slot = match slot.as_str() {
            "A" => penumbra_mtk::hacc::BootPartition::A,
            "B" => penumbra_mtk::hacc::BootPartition::B,
            _ => panic!("unknown boot slot: {slot}"),
        };

        callbacks::device::set_active_slot(self, slot);
    }

    #[qslot]
    pub(crate) fn active_slot_loaded(&mut self, slot: String) {
        self.active_slot = slot;
        self.active_slot_changed();
    }
}

impl AppState {
    pub(crate) fn push_raw_logs(&mut self, lines: Vec<String>) {
        if lines.is_empty() {
            return;
        }
        logs::push_lines(&mut self.logs, lines.clone());
        self.logs_appended(lines);
        self.logs_changed();
    }

    pub(crate) fn log_info(&mut self, message: &str) {
        let line = logs::format_and_print(logs::Level::Info, message);
        self.push_raw_logs(vec![line]);
    }

    pub(crate) fn log_error(&mut self, message: &str) {
        let line = logs::format_and_print(logs::Level::Error, message);
        self.push_raw_logs(vec![line]);
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            da_file: String::new(),
            auth_file: String::new(),
            preloader_file: String::new(),
            page: Page::Steps as u8,
            skip_conn_page: env::args().any(|arg| arg == "--skip-conn"),
            logs: Vec::new(),
            verbose_logs: logs::is_verbose(),
            repo: serde_json::Value::Null,
            connected: false,
            device_present: false,
            connecting: false,
            chip_name: String::new(),
            chip_platform: String::new(),
            device_name: String::new(),
            selected_codename: String::new(),
            connection_error: String::new(),
            connection_error_hint: String::new(),
            connection_requires_reboot: false,
            connect_generation: Arc::new(AtomicI32::new(0)),
            device_tx: Arc::new(Mutex::new(None)),
            need_setup: false,
            missing_setup: String::new(),
            setup_error: String::new(),
            setup_hint: String::new(),
            setup_command: String::new(),
            setup_installing: false,
            templates_cancel: Arc::new(AtomicBool::new(false)),
            active_slot: String::new(),
        }
    }
}
