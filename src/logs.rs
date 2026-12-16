//! Single logging entry point: every line is printed to the console and
//! appended to the `Vec<String>` used by QML.
//!
//! Also wraps `env_logger` so `log` crate output (for example from
//! `penumbra-mtk`) is mirrored into `AppState.logs` while keeping stdout
//! logging unchanged.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use qtbridge::{QmlMethodInvoker, invoke_method};

pub const MAX_LOG_LINES: usize = 10_000;
const FLUSH_INTERVAL: Duration = Duration::from_millis(75);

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
    pending: VecDeque<String>,
    attached: bool,
    in_flight: bool,
    last_flush: Option<Instant>,
}

static LOG_BRIDGE: OnceLock<(Mutex<LogBridge>, Condvar)> = OnceLock::new();

fn bridge() -> &'static (Mutex<LogBridge>, Condvar) {
    LOG_BRIDGE.get_or_init(|| {
        (
            Mutex::new(LogBridge {
                pending: VecDeque::new(),
                attached: false,
                in_flight: false,
                last_flush: None,
            }),
            Condvar::new(),
        )
    })
}

fn push_bounded(queue: &mut VecDeque<String>, line: String) {
    if queue.len() >= MAX_LOG_LINES {
        let excess = queue.len() + 1 - MAX_LOG_LINES;
        queue.drain(..excess);
    }
    queue.push_back(line);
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
    let (lock, cvar) = bridge();
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    push_bounded(&mut guard.pending, line);
    if guard.attached && !guard.in_flight && guard.pending.len() == 1 {
        cvar.notify_one();
    }
}

/// Initializes the global `log` logger, mirroring records that pass the
/// configured filter into the QML log buffer.
pub fn init(verbose: bool) {
    set_verbose(verbose);
    let _ = log::set_boxed_logger(Box::new(AppLogger::new()));
}

/// Registers the `AppState` QML invoker so future `log` crate records are
/// coalesced into batches and forwarded to `appendRawLogs`, and returns any
/// records buffered before QML finished initializing.
pub fn attach_invoker(invoker: QmlMethodInvoker) -> Vec<String> {
    let (lock, cvar) = bridge();
    let initial = {
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.attached = true;
        guard.in_flight = false;
        guard.last_flush = None;
        guard.pending.drain(..).collect::<Vec<_>>()
    };

    std::thread::spawn(move || {
        loop {
            let batch = {
                let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    while guard.in_flight || guard.pending.is_empty() {
                        guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                    }

                    if let Some(last) = guard.last_flush {
                        let elapsed = last.elapsed();
                        if elapsed < FLUSH_INTERVAL {
                            let wait = FLUSH_INTERVAL - elapsed;
                            let (g, _) = cvar
                                .wait_timeout(guard, wait)
                                .unwrap_or_else(|e| e.into_inner());
                            guard = g;
                            continue;
                        }
                    }

                    guard.in_flight = true;
                    break guard.pending.drain(..).collect::<Vec<_>>();
                }
            };

            if !batch.is_empty() {
                invoke_method!(invoker, "appendRawLogs", batch);
            } else {
                mark_flush_complete();
            }
        }
    });

    initial
}

/// Called on the Qt UI thread after `appendRawLogs` finishes processing a
/// batch so the bridge thread can coalesce and send the next batch without
/// flooding Qt's event queue.
pub fn mark_flush_complete() {
    let (lock, cvar) = bridge();
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    guard.in_flight = false;
    guard.last_flush = Some(Instant::now());
    if !guard.pending.is_empty() {
        cvar.notify_one();
    }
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

pub fn push_lines(logs: &mut Vec<String>, mut lines: Vec<String>) {
    if lines.is_empty() {
        return;
    }
    if lines.len() >= MAX_LOG_LINES {
        let start = lines.len() - MAX_LOG_LINES;
        logs.clear();
        logs.extend(lines.drain(start..));
        return;
    }
    let total = logs.len() + lines.len();
    if total > MAX_LOG_LINES {
        logs.drain(..(total - MAX_LOG_LINES));
    }
    logs.extend(lines);
}

pub fn format_and_print(level: Level, message: &str) -> String {
    let line = format!("[PENUMBRA] [{}] {}", level.tag(), message);
    println!("{line}");
    line
}

pub fn record(logs: &mut Vec<String>, level: Level, message: &str) {
    let line = format_and_print(level, message);
    push_line(logs, line);
}

#[allow(dead_code)]
pub fn debug(logs: &mut Vec<String>, message: &str) {
    if is_verbose() {
        record(logs, Level::Debug, message);
    }
}

#[allow(dead_code)]
pub fn info(logs: &mut Vec<String>, message: &str) {
    record(logs, Level::Info, message);
}

#[allow(dead_code)]
pub fn warn(logs: &mut Vec<String>, message: &str) {
    record(logs, Level::Warn, message);
}

#[allow(dead_code)]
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

    #[test]
    fn push_lines_caps_batches_keeping_newest() {
        let mut logs = Vec::new();
        let batch: Vec<String> = (0..(MAX_LOG_LINES + 10))
            .map(|i| format!("b {i}"))
            .collect();
        push_lines(&mut logs, batch);

        assert_eq!(logs.len(), MAX_LOG_LINES);
        assert_eq!(logs.first().map(String::as_str), Some("b 10"));
        assert_eq!(
            logs.last().map(String::as_str),
            Some(format!("b {}", MAX_LOG_LINES + 9).as_str())
        );

        push_lines(&mut logs, vec!["tail 1".to_string(), "tail 2".to_string()]);
        assert_eq!(logs.len(), MAX_LOG_LINES);
        assert_eq!(logs.first().map(String::as_str), Some("b 12"));
        assert_eq!(logs.last().map(String::as_str), Some("tail 2"));
    }

    #[test]
    fn push_bounded_caps_pending_queue() {
        let mut queue = VecDeque::new();
        for i in 0..(MAX_LOG_LINES + 3) {
            push_bounded(&mut queue, format!("q {i}"));
        }

        assert_eq!(queue.len(), MAX_LOG_LINES);
        assert_eq!(queue.front().map(String::as_str), Some("q 3"));
        assert_eq!(
            queue.back().map(String::as_str),
            Some(format!("q {}", MAX_LOG_LINES + 2).as_str())
        );
    }
}
