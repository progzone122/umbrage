//! Single logging entry point: every line is printed to the console and
//! appended to the `Vec<String>` used by QML.
//!
//! Also wraps `env_logger` so `log` crate output (for example from
//! `penumbra-mtk`) is mirrored into `AppState.logs` while keeping stdout
//! logging unchanged.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};

use qtbridge::{QmlMethodInvoker, invoke_method};

const MAX_LOG_LINES: usize = 10_000;

static VERBOSE: AtomicBool = AtomicBool::new(false);

fn level_for(verbose: bool) -> log::LevelFilter {
    if verbose {
        log::LevelFilter::Trace
    } else {
        log::LevelFilter::Info
    }
}

pub fn is_verbose() -> bool {
    VERBOSE.load(Ordering::Relaxed)
}

pub fn set_verbose(verbose: bool) {
    VERBOSE.store(verbose, Ordering::Relaxed);
    log::set_max_level(level_for(verbose));
}

struct LogBridge {
    pending: Vec<String>,
    tx: Option<Sender<String>>,
}

static LOG_BRIDGE: OnceLock<Mutex<LogBridge>> = OnceLock::new();

fn bridge() -> &'static Mutex<LogBridge> {
    LOG_BRIDGE.get_or_init(|| {
        Mutex::new(LogBridge {
            pending: Vec::new(),
            tx: None,
        })
    })
}

struct AppLogger {
    inner: env_logger::Logger,
}

impl AppLogger {
    fn new() -> Self {
        // Build `env_logger` at Trace so verbose logging can be toggled at
        // runtime without replacing the global logger; `AppLogger` and
        // `log::set_max_level` enforce the active level (Info vs Trace).
        let inner = env_logger::Builder::new()
            .filter_level(log::LevelFilter::Trace)
            .filter_module("nusb", log::LevelFilter::Off)
            .target(env_logger::Target::Stdout)
            .build();
        Self { inner }
    }

    fn allows(&self, level: log::Level) -> bool {
        level <= level_for(is_verbose())
    }
}

impl log::Log for AppLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        self.allows(metadata.level()) && self.inner.enabled(metadata)
    }

    fn log(&self, record: &log::Record) {
        if !self.allows(record.level()) || !self.inner.matches(record) {
            return;
        }

        self.inner.log(record);

        let line = format_crate_record(record);
        forward_line(line);
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

fn format_crate_record(record: &log::Record) -> String {
    format!("[{}] [{}] {}", record.target(), record.level(), record.args())
}

fn forward_line(line: String) {
    let tx = {
        let mut guard = bridge().lock().unwrap_or_else(|e| e.into_inner());
        match &guard.tx {
            Some(tx) => tx.clone(),
            None => {
                push_line(&mut guard.pending, line);
                return;
            }
        }
    };

    let _ = tx.send(line);
}

/// Initializes the global `log` logger, mirroring records that pass the
/// configured filter into the QML log buffer.
pub fn init(verbose: bool) {
    set_verbose(verbose);
    let _ = log::set_boxed_logger(Box::new(AppLogger::new()));
}

/// Registers the `AppState` QML invoker so future `log` crate records are
/// forwarded to `appendRawLog`, and returns any records buffered before QML
/// finished initializing.
pub fn attach_invoker(invoker: QmlMethodInvoker) -> Vec<String> {
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        while let Ok(line) = rx.recv() {
            invoke_method!(invoker, "appendRawLog", line);
        }
    });

    let mut guard = bridge().lock().unwrap_or_else(|e| e.into_inner());
    guard.tx = Some(tx);
    std::mem::take(&mut guard.pending)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    fn tag(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

pub fn push_line(logs: &mut Vec<String>, line: String) {
    logs.push(line);
    if logs.len() > MAX_LOG_LINES {
        let excess = logs.len() - MAX_LOG_LINES;
        logs.drain(..excess);
    }
}

pub fn record(logs: &mut Vec<String>, level: Level, message: &str) {
    let line = format!("[PENUMBRA] [{}] {}", level.tag(), message);
    println!("{line}");
    push_line(logs, line);
}

#[allow(dead_code)]
pub fn debug(logs: &mut Vec<String>, message: &str) {
    if is_verbose() {
        record(logs, Level::Debug, message);
    }
}

pub fn info(logs: &mut Vec<String>, message: &str) {
    record(logs, Level::Info, message);
}

#[allow(dead_code)]
pub fn warn(logs: &mut Vec<String>, message: &str) {
    record(logs, Level::Warn, message);
}

pub fn error(logs: &mut Vec<String>, message: &str) {
    record(logs, Level::Error, message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_formats_level_prefix() {
        let mut logs = Vec::new();
        info(&mut logs, "connected");
        error(&mut logs, "failed");

        assert_eq!(
            logs,
            vec![
                "[PENUMBRA] [INFO] connected".to_string(),
                "[PENUMBRA] [ERROR] failed".to_string(),
            ]
        );
    }

    #[test]
    fn push_line_caps_buffer_keeping_newest() {
        let mut logs = Vec::new();
        for i in 0..(MAX_LOG_LINES + 5) {
            push_line(&mut logs, format!("line {i}"));
        }

        assert_eq!(logs.len(), MAX_LOG_LINES);
        assert_eq!(logs.first().map(String::as_str), Some("line 5"));
        assert_eq!(
            logs.last().map(String::as_str),
            Some(format!("line {}", MAX_LOG_LINES + 4).as_str())
        );
    }

    #[test]
    fn verbose_toggle_updates_filter_dynamically() {
        use log::Log;

        let logger = AppLogger::new();
        let info_meta = log::Metadata::builder()
            .level(log::Level::Info)
            .target("penumbra_mtk")
            .build();
        let debug_meta = log::Metadata::builder()
            .level(log::Level::Debug)
            .target("penumbra_mtk")
            .build();
        let trace_meta = log::Metadata::builder()
            .level(log::Level::Trace)
            .target("penumbra_mtk")
            .build();
        let nusb_meta = log::Metadata::builder()
            .level(log::Level::Error)
            .target("nusb")
            .build();

        set_verbose(false);
        assert!(!is_verbose());
        assert_eq!(log::max_level(), log::LevelFilter::Info);
        assert!(logger.enabled(&info_meta));
        assert!(!logger.enabled(&debug_meta));
        assert!(!logger.enabled(&trace_meta));
        assert!(!logger.enabled(&nusb_meta));

        set_verbose(true);
        assert!(is_verbose());
        assert_eq!(log::max_level(), log::LevelFilter::Trace);
        assert!(logger.enabled(&info_meta));
        assert!(logger.enabled(&debug_meta));
        assert!(logger.enabled(&trace_meta));
        assert!(!logger.enabled(&nusb_meta));

        set_verbose(false);
        assert!(!logger.enabled(&debug_meta));
    }
}
