use std::io::{BufReader, BufWriter, Write};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use qtbridge::{invoke_method, QmlMethodInvoker, QmlObject};

use penumbra_mtk::hacc::{BootPartition, IntoBytes, LockState, OFFSET_SLOT_SUFFIX};
use penumbra_mtk::port::{ConnectionType, MtkPort, PortBackend, PortType};
use penumbra_mtk::Storage;
use umbrage::connection::{
    should_wait_for_brom_reenumeration, wait_for_reenumeration, PortIdentity, ReenumerationOutcome,
    ReenumerationTimeouts, DA_MODE_FAILED_STAGE, INITIAL_PORT_POLL_INTERVAL,
    MAX_REENUMERATION_RETRIES,
};

use crate::state::{AppState, Page};

pub(crate) struct ConnectTask {
    pub generation: i32,
    pub connect_generation: Arc<AtomicI32>,
    pub da: &'static [u8],
    pub auth: Option<&'static [u8]>,
    pub preloader: Option<&'static [u8]>,
    pub invoker: QmlMethodInvoker,
}

/// A command sent to the worker thread that owns the `Device`.
///
/// `Device` isn't `Send`, so it stays on the thread that created it and every
/// operation is routed there over an mpsc channel.
pub(crate) enum DeviceCommand {
    Connect(ConnectTask),
    Disconnect,
    SetBootloaderLock {
        unlock: bool,
        invoker: QmlMethodInvoker,
    },
    ReadPartitions {
        targets: Vec<PartitionTarget>,
        directory: String,
        log_invoker: QmlMethodInvoker,
        progress_invokers: Vec<QmlMethodInvoker>,
    },
    WritePartitions {
        targets: Vec<PartitionTarget>,
        log_invoker: QmlMethodInvoker,
        progress_invokers: Vec<QmlMethodInvoker>,
    },
    ErasePartitions {
        targets: Vec<PartitionTarget>,
        log_invoker: QmlMethodInvoker,
        progress_invokers: Vec<QmlMethodInvoker>,
    },
    RunReadWriteOperations {
        operations: Vec<RawOperation>,
        log_invoker: QmlMethodInvoker,
        progress_invokers: Vec<QmlMethodInvoker>,
    },
    RequestPartitions {
        invoker: QmlMethodInvoker,
    },
    RebootToMode {
        bootmode: penumbra_mtk::BootMode,
        invoker: QmlMethodInvoker,
    },
    RequestGetActiveSlot {
        invoker: QmlMethodInvoker,
    },
    RequestSetActiveSlot {
        slot: BootPartition,
        invoker: QmlMethodInvoker,
    },
}

/// Spawns the device worker thread and returns the command sender. The worker
/// owns `Option<Device>` and processes commands one at a time, keeping the
/// connection alive between operations.
pub(crate) fn spawn_device_worker() -> Sender<DeviceCommand> {
    let (tx, rx) = mpsc::channel::<DeviceCommand>();

    std::thread::spawn(move || {
        worker_loop(rx);
    });

    tx
}

static WATCH_STARTED: AtomicBool = AtomicBool::new(false);
const WATCH_INTERVAL: std::time::Duration = std::time::Duration::from_millis(700);

/// Consecutive polls that must agree before a presence change is reported.
/// The device drops off the bus briefly while it re-enumerates from BROM to
/// DA, and reporting that blip would tear down a live session.
const PRESENCE_CONFIRM_POLLS: u32 = 3;

/// Spawns a thread that keeps checking for a known MTK port (BROM, Preloader or
/// DA) and reports presence changes to the QML thread. It goes through
/// `PortBackend::Auto`, the same backend selection the connect path uses.
pub fn start_device_watch(state: &mut AppState) {
    if WATCH_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    let invoker = state.get_qml_method_invoker();
    std::thread::spawn(move || {
        #[cfg(windows)]
        let usb_ctx = match rusb::Context::new() {
            Ok(ctx) => ctx,
            Err(e) => {
                invoke_method!(invoker, "appendLog", format!("USB watch init failed: {e}"));
                return;
            }
        };

        let mut last: Option<bool> = None;
        let mut streak: u32 = 0;

        loop {
            #[cfg(windows)]
            let present = is_mtk_device_present(&usb_ctx);

            #[cfg(not(windows))]
            let present = matches!(
                PortType::find_device(None, None, PortBackend::Auto),
                Ok(Some(_))
            );

            if last == Some(present) {
                streak = 0;
            } else {
                streak += 1;
                if streak >= PRESENCE_CONFIRM_POLLS {
                    invoke_method!(invoker, "devicePresenceChanged", present);
                    last = Some(present);
                    streak = 0;
                }
            }

            std::thread::sleep(WATCH_INTERVAL);
        }
    });
}

fn worker_loop(rx: Receiver<DeviceCommand>) {
    // The device lives only on this thread.
    let mut device: Option<penumbra_mtk::Device<'static, PortType>> = None;

    while let Ok(cmd) = rx.recv() {
        match cmd {
            DeviceCommand::Connect(task) => {
                connect_on_worker(&mut device, task);
            }
            DeviceCommand::Disconnect => {
                if let Some(dev) = device.take() {
                    close_device(dev);
                }
            }
            DeviceCommand::SetBootloaderLock { unlock, invoker } => {
                if let Some(dev) = device.as_mut() {
                    set_bootloader_lock_on_worker(dev, unlock, &invoker);
                } else {
                    invoke_method!(
                        invoker,
                        "bootloaderLockFinished",
                        false,
                        "No device connected".to_string()
                    );
                }
            }
            DeviceCommand::ReadPartitions {
                targets,
                directory,
                log_invoker,
                progress_invokers,
            } => {
                if let Some(dev) = device.as_mut() {
                    run_partitions_on_worker(
                        dev,
                        targets,
                        PartitionOperation::Read {
                            directory: &directory,
                        },
                        &log_invoker,
                        progress_invokers,
                    );
                } else {
                    invoke_method!(
                        log_invoker,
                        "partitionFinished",
                        false,
                        "No device connected".to_string()
                    );
                }
            }
            DeviceCommand::WritePartitions {
                targets,
                log_invoker,
                progress_invokers,
            } => {
                if let Some(dev) = device.as_mut() {
                    run_partitions_on_worker(
                        dev,
                        targets,
                        PartitionOperation::Write,
                        &log_invoker,
                        progress_invokers,
                    );
                } else {
                    invoke_method!(
                        log_invoker,
                        "partitionFinished",
                        false,
                        "No device connected".to_string()
                    );
                }
            }
            DeviceCommand::ErasePartitions {
                targets,
                log_invoker,
                progress_invokers,
            } => {
                if let Some(dev) = device.as_mut() {
                    run_partitions_on_worker(
                        dev,
                        targets,
                        PartitionOperation::Erase,
                        &log_invoker,
                        progress_invokers,
                    );
                } else {
                    invoke_method!(
                        log_invoker,
                        "partitionFinished",
                        false,
                        "No device connected".to_string()
                    );
                }
            }
            DeviceCommand::RunReadWriteOperations {
                operations,
                log_invoker,
                progress_invokers,
            } => {
                if let Some(dev) = device.as_mut() {
                    run_read_write_operations_on_worker(
                        dev,
                        operations,
                        &log_invoker,
                        progress_invokers,
                    );
                } else {
                    invoke_method!(
                        log_invoker,
                        "readWriteFinished",
                        false,
                        "No device connected".to_string()
                    );
                }
            }
            DeviceCommand::RequestPartitions { invoker } => {
                if let Some(dev) = device.as_mut() {
                    let partitions = dev.partitions();
                    let entries: Vec<serde_json::Value> = partitions
                        .iter()
                        .map(|p| {
                            serde_json::json!({
                                "name": p.name,
                                "size": format_size(p.size),
                            })
                        })
                        .collect();
                    invoke_method!(invoker, "partitionsLoaded", entries);
                } else {
                    invoke_method!(invoker, "partitionsLoaded", Vec::<serde_json::Value>::new());
                }
            }
            DeviceCommand::RebootToMode { bootmode, invoker } => {
                if let Some(dev) = device.as_mut() {
                    reboot_to_mode_on_worker(dev, bootmode, &invoker);
                } else {
                    invoke_method!(
                        invoker,
                        "rebootToModeFinished",
                        false,
                        "No device connected".to_string()
                    );
                }
            }
            DeviceCommand::RequestGetActiveSlot { invoker } => {
                let slot = match device.as_mut() {
                    Some(dev) => dev
                        .get_bootctrl()
                        .ok()
                        .map(|bootctrl| format!("{:?}", bootctrl.get_active_slot()))
                        .unwrap_or_default(),

                    None => String::new(),
                };

                invoke_method!(invoker, "activeSlotLoaded", slot);
            }
            DeviceCommand::RequestSetActiveSlot { slot, invoker } => {
                if let Some(dev) = device.as_mut() {
                    set_active_slot_on_worker(dev, slot, &invoker);
                } else {
                    invoke_method!(
                        invoker,
                        "slotSwitchFinished",
                        false,
                        "No device connected".to_string()
                    );
                }
            }
        }
    }
}

fn bump_connect_generation(counter: &AtomicI32) -> i32 {
    counter.fetch_add(1, Ordering::SeqCst).wrapping_add(1)
}

fn close_device(mut dev: penumbra_mtk::Device<'static, PortType>) {
    let _ = dev.port_mut().close();
}

fn notify_connection_error(
    invoker: &QmlMethodInvoker,
    generation: i32,
    stage: &str,
    err: &penumbra_mtk::Error,
) {
    let info = umbrage::connection::classify_connection_error(stage, err);
    invoke_method!(
        invoker,
        "connectionFinished",
        generation,
        false,
        info.raw_message,
        info.user_hint.unwrap_or_default().to_string(),
        info.requires_hard_reboot,
        String::new(),
        String::new()
    );
}

fn notify_connection_success(
    invoker: &QmlMethodInvoker,
    generation: i32,
    chip_name: String,
    chip_platform: String,
) {
    invoke_method!(
        invoker,
        "connectionFinished",
        generation,
        true,
        String::new(),
        String::new(),
        false,
        chip_name,
        chip_platform
    );
}

/// Waits for an MTK device, connects, handshakes and enters DA mode.
/// When a Preloader session rejects DA upload with a DAA verification error
/// (`0x2001` or `0x7024`), waits briefly for a BROM reset and retries on a
/// fresh `Device`.
fn connect_on_worker(
    device: &mut Option<penumbra_mtk::Device<'static, PortType>>,
    task: ConnectTask,
) {
    if let Some(prev_dev) = device.take() {
        close_device(prev_dev);
    }

    let is_cancelled = || task.connect_generation.load(Ordering::SeqCst) != task.generation;
    if is_cancelled() {
        return;
    }

    let invoker = &task.invoker;
    let log = |msg: String| {
        invoke_method!(invoker, "appendLog", msg);
    };

    log("Waiting for MTK USB device...".to_string());
    let mut port = loop {
        if is_cancelled() {
            return;
        }
        match PortType::find_and_open(None, None, PortBackend::Auto) {
            Ok(Some(p)) => {
                log(format!("Port found: {}", p.get_port_name()));
                break p;
            }
            Ok(None) => {}
            Err(e) => log(format!("Port scan error: {e}")),
        }
        std::thread::sleep(INITIAL_PORT_POLL_INTERVAL);
    };

    for attempt in 0..=MAX_REENUMERATION_RETRIES {
        if is_cancelled() {
            let _ = port.close();
            return;
        }

        let mut builder = penumbra_mtk::DeviceBuilder::new(port).with_da_data(task.da);
        if let Some(auth) = task.auth {
            builder = builder.with_auth(auth);
        }
        if let Some(preloader) = task.preloader {
            builder = builder.with_preloader(preloader);
        }

        log("Building Device...".to_string());
        let mut dev = match builder.build() {
            Ok(d) => {
                log("Device built successfully".to_string());
                d
            }
            Err(e) => {
                if !is_cancelled() {
                    notify_connection_error(invoker, task.generation, "Build failed", &e);
                }
                return;
            }
        };

        if is_cancelled() {
            close_device(dev);
            return;
        }

        log("Initializing device (handshake)...".to_string());
        let failure = if let Err(e) = dev.init() {
            Some(("Init failed", e))
        } else if is_cancelled() {
            close_device(dev);
            return;
        } else {
            log("Handshake complete".to_string());
            let chip_label = dev
                .devinfo()
                .chip()
                .map(|c| c.to_string())
                .unwrap_or_default();
            log(format!(
                "Device info: HW=0x{:04X}, Chip={}, Mode={:?}",
                dev.devinfo().hw_code(),
                chip_label,
                dev.get_connection_type(),
            ));

            log("Entering DA mode...".to_string());
            if let Err(e) = dev.enter_da_mode() {
                Some((DA_MODE_FAILED_STAGE, e))
            } else {
                None
            }
        };

        let Some((stage, err)) = failure else {
            if is_cancelled() {
                close_device(dev);
                return;
            }
            log("DA mode OK".to_string());

            let chip = dev.devinfo().chip();
            // Clean platform identifier (like "MT6768") used to match the scatter
            // file's `platform` field. `Debug` on SoC prints the variant name.
            let chip_platform = chip.map(|c| format!("{c:?}")).unwrap_or_default();
            let chip_name = chip.map(|c| c.to_string()).unwrap_or_default();

            *device = Some(dev);
            log("Device stored in App state".to_string());

            notify_connection_success(invoker, task.generation, chip_name, chip_platform);
            return;
        };

        if is_cancelled() {
            close_device(dev);
            return;
        }

        let prev_conn_type = dev.get_connection_type();
        if attempt >= MAX_REENUMERATION_RETRIES
            || !should_wait_for_brom_reenumeration(stage, prev_conn_type, &err)
        {
            close_device(dev);
            notify_connection_error(invoker, task.generation, stage, &err);
            return;
        }

        let prev_identity = PortIdentity::from_port(dev.port());
        close_device(dev);
        let formatted_err = umbrage::connection::classify_connection_error(stage, &err).raw_message;
        log(format!(
            "Preloader rejected DA ({formatted_err}); waiting up to 3s to see if device resets into BROM mode..."
        ));

        match wait_for_reenumeration(
            &prev_identity,
            ReenumerationTimeouts::default(),
            is_cancelled,
            log,
        ) {
            ReenumerationOutcome::Reconnected(mut new_port) => {
                let new_mode = new_port.connection_type();
                let new_name = new_port.get_port_name();
                if new_mode != ConnectionType::Brom {
                    let _ = new_port.close();
                    log(format!(
                        "Device re-enumerated in {new_mode:?} mode ({new_name}) instead of BROM; reporting DAA error"
                    ));
                    notify_connection_error(invoker, task.generation, stage, &err);
                    return;
                }

                log(format!(
                    "Device re-enumerated in BROM mode ({new_name}); retrying connection on fresh Device (attempt {}/{})",
                    attempt + 2,
                    MAX_REENUMERATION_RETRIES + 1
                ));
                port = new_port;
            }
            ReenumerationOutcome::Cancelled => return,
            ReenumerationOutcome::DisconnectTimeout => {
                log("Device did not reset into BROM within 3s; reporting DAA error".to_string());
                notify_connection_error(invoker, task.generation, stage, &err);
                return;
            }
            ReenumerationOutcome::AppearTimeout => {
                log(
                    "Device disconnected after Preloader DAA error and did not reappear within 10s; reporting DAA error"
                        .to_string(),
                );
                notify_connection_error(invoker, task.generation, stage, &err);
                return;
            }
        }
    }
}

fn set_bootloader_lock_on_worker(
    dev: &mut penumbra_mtk::Device<'static, PortType>,
    unlock: bool,
    invoker: &QmlMethodInvoker,
) {
    let action = if unlock { "Unlock" } else { "Lock" };
    let label = action.to_lowercase();
    let log = |msg: String| {
        invoke_method!(invoker, "appendLog", msg.clone());
        invoke_method!(invoker, "actionProgress", msg);
    };

    log(format!("[{action}] Acquiring device handle..."));
    log(format!(
        "[{action}] Device acquired: HW=0x{:04X}",
        dev.devinfo().hw_code(),
    ));

    let flag = if unlock {
        LockState::Unlock
    } else {
        LockState::Lock
    };

    log(format!(
        "[{action}] Preparing to {label} bootloader (seccfg) — flag={label}..."
    ));

    match dev.set_seccfg_lock_state(flag) {
        Ok(()) => {
            log(format!("[{action}] Bootloader {label}ed successfully."));
            log("[NOTE] Reboot the device to apply the new lock state.".to_string());
            invoke_method!(
                invoker,
                "bootloaderLockFinished",
                true,
                format!("Bootloader {label}ed successfully.")
            );
        }
        Err(e) => {
            let msg = format!(
                "Failed to {label} the bootloader: {e}. The device may not support this operation, DA may be protected, or seccfg could not be parsed/written. No changes were applied."
            );
            log(format!("[{action}] ERROR: {msg}"));
            invoke_method!(invoker, "bootloaderLockFinished", false, msg);
        }
    }
}

#[derive(serde::Deserialize, Clone)]
pub(crate) struct PartitionTarget {
    name: String,
    #[serde(default)]
    file: String,
}

#[derive(serde::Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RawOperation {
    action: String,
    start_address: String,
    end_address: String,
    #[serde(default)]
    file: String,
}

fn parse_hex_u64(raw: &str) -> Result<u64, String> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    u64::from_str_radix(hex, 16).map_err(|e| format!("Invalid hex address '{raw}': {e}"))
}

// Computes the whole-percent progress across a multi-item batch (item 2 of 4
// at 50% is 37%). Returns `Some(pct)` only when the integer percent changes.
fn compute_transfer_progress(
    index: usize,
    count: usize,
    pct_cell: &AtomicI64,
    done: u64,
    total: u64,
) -> Option<i32> {
    let fraction = if total == 0 {
        1.0
    } else {
        done as f64 / total as f64
    };
    let pct = (((index as f64 + fraction) / count.max(1) as f64) * 100.0).round() as i64;

    if pct == pct_cell.load(Ordering::Relaxed) {
        return None;
    }
    pct_cell.store(pct, Ordering::Relaxed);
    Some(pct as i32)
}

// Reports the progress of the whole operation, not just the current
// partition: partition 2 of 4 at 50% is 37%. Fires only on a whole-percent
// change.
fn report_progress(
    invoker: &QmlMethodInvoker,
    name: &str,
    index: usize,
    count: usize,
    pct_cell: &AtomicI64,
    done: u64,
    total: u64,
) {
    let Some(pct) = compute_transfer_progress(index, count, pct_cell, done, total) else {
        return;
    };

    invoke_method!(
        invoker,
        "partitionProgress",
        format!("{name}: {} / {}", format_size(done), format_size(total)),
        pct
    );
}

// Replaces path separators so a partition name can't escape the output dir.
fn sanitize_file_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c == '/' || c == '\\' || c == ':' {
                '_'
            } else {
                c
            }
        })
        .collect()
}

enum PartitionOperation<'a> {
    Read { directory: &'a str },
    Write,
    Erase,
}

// Scales protocol progress callbacks into `(done_bytes, total_bytes)` when the
// partition byte size is known. XFlash reports `(erased_bytes, part.size)`,
// whereas XML DA reports `(percent, 100)`.
fn normalize_erase_progress(done: u64, total: u64, part_size: Option<u64>) -> Option<(u64, u64)> {
    let sz = part_size.filter(|&s| s > 0)?;
    if total == 0 {
        return Some((sz, sz));
    }
    if total == sz {
        return Some((done.min(sz), sz));
    }
    let scaled = ((u128::from(done) * u128::from(sz)) / u128::from(total)) as u64;
    Some((scaled.min(sz), sz))
}

fn run_partitions_on_worker(
    dev: &mut penumbra_mtk::Device<'static, PortType>,
    targets: Vec<PartitionTarget>,
    operation: PartitionOperation<'_>,
    log_invoker: &QmlMethodInvoker,
    progress_invokers: Vec<QmlMethodInvoker>,
) {
    let log = |msg: String| {
        invoke_method!(log_invoker, "appendLog", msg.clone());
        invoke_method!(log_invoker, "partitionLog", msg);
    };

    let verb = match operation {
        PartitionOperation::Read { .. } => "Reading",
        PartitionOperation::Write => "Writing",
        PartitionOperation::Erase => "Erasing",
    };
    let count = targets.len();
    let mut failures = 0usize;

    for (index, (target, progress_invoker)) in targets
        .into_iter()
        .zip(progress_invokers.into_iter())
        .enumerate()
    {
        let name = target.name.clone();

        match operation {
            PartitionOperation::Read { directory } => {
                let file_name = sanitize_file_name(&name);
                let path = format!("{directory}/{file_name}.img");
                log(format!("{verb} partition '{name}' -> {path}..."));

                let mut file = match std::fs::File::create(&path) {
                    Ok(f) => f,
                    Err(e) => {
                        log(format!("ERROR: Failed to create {path}: {e}"));
                        failures += 1;
                        continue;
                    }
                };

                let pct_cell = AtomicI64::new(-1);
                let inv = progress_invoker;
                let n = name.clone();
                let res = dev.read_partition(&name, &mut file, move |done, total| {
                    report_progress(&inv, &n, index, count, &pct_cell, done, total);
                });

                if let Err(e) = res {
                    log(format!("ERROR: Failed to read '{name}': {e}"));
                    failures += 1;
                } else {
                    log(format!("Finished reading '{name}'."));
                }
            }
            PartitionOperation::Write => {
                if target.file.is_empty() {
                    log(format!("ERROR: No file chosen for partition '{name}'."));
                    failures += 1;
                    continue;
                }

                let src_path = umbrage::file_uri_to_path(&target.file);
                log(format!("{verb} partition '{name}' <- {src_path}..."));

                let mut file = match std::fs::File::open(&src_path) {
                    Ok(f) => f,
                    Err(e) => {
                        log(format!("ERROR: Failed to open {src_path}: {e}"));
                        failures += 1;
                        continue;
                    }
                };

                let size = match file.metadata() {
                    Ok(m) => m.len() as u64,
                    Err(e) => {
                        log(format!("ERROR: Failed to stat {src_path}: {e}"));
                        failures += 1;
                        continue;
                    }
                };

                let pct_cell = AtomicI64::new(-1);
                let inv = progress_invoker;
                let n = name.clone();
                let res = dev.write_partition(&name, size, &mut file, move |done, total| {
                    report_progress(&inv, &n, index, count, &pct_cell, done, total);
                });

                if let Err(e) = res {
                    log(format!("ERROR: Failed to write '{name}': {e}"));
                    failures += 1;
                } else {
                    log(format!("Finished writing '{name}'."));
                }
            }
            PartitionOperation::Erase => {
                let part_size = dev.get_partition(&name).map(|p| p.size);
                log(format!("{verb} partition '{name}'..."));

                let pct_cell = AtomicI64::new(-1);
                let inv = progress_invoker;
                let n = name.clone();
                let res = dev.erase_partition(&name, move |done, total| {
                    if let Some((norm_done, norm_total)) =
                        normalize_erase_progress(done, total, part_size)
                    {
                        report_progress(&inv, &n, index, count, &pct_cell, norm_done, norm_total);
                    } else if let Some(pct) =
                        compute_transfer_progress(index, count, &pct_cell, done, total)
                    {
                        let detail = if total == 100 {
                            format!("{n}: {}%", done.min(100))
                        } else {
                            format!("{n}: {} / {}", format_size(done), format_size(total))
                        };
                        invoke_method!(inv, "partitionProgress", detail, pct);
                    }
                });

                if let Err(e) = res {
                    log(format!("ERROR: Failed to erase '{name}': {e}"));
                    failures += 1;
                } else {
                    log(format!("Finished erasing '{name}'."));
                }
            }
        }
    }

    if failures == 0 {
        invoke_method!(
            log_invoker,
            "partitionFinished",
            true,
            format!("{verb} completed for {n} partition(s).", n = count)
        );
    } else {
        invoke_method!(
            log_invoker,
            "partitionFinished",
            false,
            format!(
                "{verb} finished with {failures} error(s) out of {n} partition(s).",
                n = count
            )
        );
    }
}

fn run_read_write_operations_on_worker(
    dev: &mut penumbra_mtk::Device<'static, PortType>,
    operations: Vec<RawOperation>,
    log_invoker: &QmlMethodInvoker,
    progress_invokers: Vec<QmlMethodInvoker>,
) {
    let log = |msg: String| {
        invoke_method!(log_invoker, "appendLog", msg.clone());
        invoke_method!(log_invoker, "readWriteLog", msg);
    };

    let user_section = match dev.get_storage() {
        Some(storage) => storage.get_user_part(),
        None => {
            let msg = "Failed to detect device storage.".to_string();
            log(format!("ERROR: {msg}"));
            invoke_method!(log_invoker, "readWriteFinished", false, msg);
            return;
        }
    };

    let count = operations.len();
    let mut failures = 0usize;

    for (index, (op, progress_invoker)) in operations
        .into_iter()
        .zip(progress_invokers.into_iter())
        .enumerate()
    {
        let start = match parse_hex_u64(&op.start_address) {
            Ok(v) => v,
            Err(e) => {
                log(format!("ERROR: {e}"));
                failures += 1;
                continue;
            }
        };
        let end = match parse_hex_u64(&op.end_address) {
            Ok(v) => v,
            Err(e) => {
                log(format!("ERROR: {e}"));
                failures += 1;
                continue;
            }
        };
        if end <= start {
            log(format!(
                "ERROR: Invalid range 0x{start:x} - 0x{end:x}: end address must be greater than start address."
            ));
            failures += 1;
            continue;
        }
        let length = end - start;
        let label = format!("0x{start:x}-0x{end:x}");

        match op.action.as_str() {
            "read" => {
                if op.file.trim().is_empty() {
                    log(format!("ERROR: No file specified for {label}."));
                    failures += 1;
                    continue;
                }
                let path = umbrage::file_uri_to_path(&op.file);

                log(format!(
                    "Reading {label} ({}) -> {path}...",
                    format_size(length)
                ));

                let file = match std::fs::File::create(&path) {
                    Ok(f) => f,
                    Err(e) => {
                        log(format!("ERROR: Failed to create {path}: {e}"));
                        failures += 1;
                        continue;
                    }
                };
                let mut writer = BufWriter::new(file);

                let pct_cell = AtomicI64::new(-1);
                let inv = progress_invoker;
                let lbl = label.clone();
                let res = dev.read_offset(
                    start,
                    length,
                    user_section,
                    &mut writer,
                    move |done, total| {
                        if let Some(pct) =
                            compute_transfer_progress(index, count, &pct_cell, done, total)
                        {
                            invoke_method!(
                                inv,
                                "readWriteProgress",
                                format!(
                                    "READ {lbl}: {} / {}",
                                    format_size(done),
                                    format_size(total)
                                ),
                                pct
                            );
                        }
                    },
                );

                if let Err(e) = res {
                    log(format!("ERROR: Failed to read {label}: {e}"));
                    failures += 1;
                } else if let Err(e) = writer.flush() {
                    log(format!("ERROR: Failed to flush {path}: {e}"));
                    failures += 1;
                } else {
                    log(format!("Finished reading {label} -> {path}."));
                }
            }
            "write" => {
                if op.file.trim().is_empty() {
                    log(format!("ERROR: No file specified for {label}."));
                    failures += 1;
                    continue;
                }
                let path = umbrage::file_uri_to_path(&op.file);

                log(format!(
                    "Writing {label} ({}) <- {path}...",
                    format_size(length)
                ));

                let file = match std::fs::File::open(&path) {
                    Ok(f) => f,
                    Err(e) => {
                        log(format!("ERROR: Failed to open {path}: {e}"));
                        failures += 1;
                        continue;
                    }
                };
                let file_size = match file.metadata() {
                    Ok(m) => m.len(),
                    Err(e) => {
                        log(format!("ERROR: Failed to stat {path}: {e}"));
                        failures += 1;
                        continue;
                    }
                };
                if file_size < length {
                    log(format!(
                        "ERROR: Input file '{path}' is smaller than range {label} ({} < {}).",
                        format_size(file_size),
                        format_size(length)
                    ));
                    failures += 1;
                    continue;
                }
                let mut reader = BufReader::new(file);

                let pct_cell = AtomicI64::new(-1);
                let inv = progress_invoker;
                let lbl = label.clone();
                let res = dev.write_offset(
                    start,
                    length,
                    user_section,
                    &mut reader,
                    move |done, total| {
                        if let Some(pct) =
                            compute_transfer_progress(index, count, &pct_cell, done, total)
                        {
                            invoke_method!(
                                inv,
                                "readWriteProgress",
                                format!(
                                    "WRITE {lbl}: {} / {}",
                                    format_size(done),
                                    format_size(total)
                                ),
                                pct
                            );
                        }
                    },
                );

                if let Err(e) = res {
                    log(format!("ERROR: Failed to write {label}: {e}"));
                    failures += 1;
                } else {
                    log(format!("Finished writing {label} <- {path}."));
                }
            }
            "erase" => {
                log(format!("Erasing {label} ({})...", format_size(length)));

                let pct_cell = AtomicI64::new(-1);
                let inv = progress_invoker;
                let lbl = label.clone();
                let res = dev.erase_offset(start, length, user_section, move |done, total| {
                    let (norm_done, norm_total) =
                        normalize_erase_progress(done, total, Some(length))
                            .unwrap_or((done, total));
                    if let Some(pct) =
                        compute_transfer_progress(index, count, &pct_cell, norm_done, norm_total)
                    {
                        invoke_method!(
                            inv,
                            "readWriteProgress",
                            format!(
                                "ERASE {lbl}: {} / {}",
                                format_size(norm_done),
                                format_size(norm_total)
                            ),
                            pct
                        );
                    }
                });

                if let Err(e) = res {
                    log(format!("ERROR: Failed to erase {label}: {e}"));
                    failures += 1;
                } else {
                    log(format!("Finished erasing {label}."));
                }
            }
            other => {
                log(format!(
                    "ERROR: Unknown operation action '{other}' for {label}."
                ));
                failures += 1;
            }
        }
    }

    if failures == 0 {
        invoke_method!(
            log_invoker,
            "readWriteFinished",
            true,
            format!("Completed {count} operation(s).")
        );
    } else {
        invoke_method!(
            log_invoker,
            "readWriteFinished",
            false,
            format!("Finished with {failures} error(s) out of {count} operation(s).")
        );
    }
}

// Formats a byte count as a compact string (e.g. `3.5GB`).
pub(crate) fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];

    let mut value = bytes as f64;
    let mut unit = 0usize;

    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        format!("{bytes}{}", UNITS[unit])
    } else {
        format!("{value:.1}{}", UNITS[unit])
    }
}

// ---------------------------------------------------------------------------
// Public entry points (QObject slots). These only enqueue commands to the
// worker; actual device I/O happens there.
// ---------------------------------------------------------------------------

fn set_connection_error(
    state: &mut AppState,
    message: String,
    hint: String,
    requires_reboot: bool,
) {
    state.connection_error = message;
    state.connection_error_changed();
    state.connection_error_hint = hint;
    state.connection_error_hint_changed();
    state.connection_requires_reboot = requires_reboot;
    state.connection_requires_reboot_changed();
}

fn clear_connection_error(state: &mut AppState) {
    set_connection_error(state, String::new(), String::new(), false);
}

pub fn connect_device(state: &mut AppState) {
    if state.connecting || state.connected {
        return;
    }

    state.connecting = true;
    state.connecting_changed();
    clear_connection_error(state);

    let da_path = umbrage::file_uri_to_path(&state.da_file);
    let auth_path = umbrage::file_uri_to_path(&state.auth_file);
    let preloader_path = umbrage::file_uri_to_path(&state.preloader_file);

    state.append_log(format!("DA path: {da_path}"));
    state.append_log(format!("AUTH path: {auth_path}"));
    state.append_log(format!("PRELOADER path: {preloader_path}"));

    let da_data = std::fs::read(&da_path).ok();
    let auth_data = if auth_path.is_empty() {
        None
    } else {
        std::fs::read(&auth_path).ok()
    };
    let preloader_data = if preloader_path.is_empty() {
        None
    } else {
        std::fs::read(&preloader_path).ok()
    };

    state.append_log(format!(
        "Files loaded: DA={}, AUTH={}, PRELOADER={}",
        da_data.as_ref().map_or("no", |_| "yes"),
        auth_data.as_ref().map_or("skipped", |_| "yes"),
        preloader_data.as_ref().map_or("skipped", |_| "yes"),
    ));

    // The worker owns the Device for its whole life, so the file buffers
    // must outlive the worker: leak them into 'static slices.
    let da = da_data
        .as_ref()
        .map(|v| Box::leak(v.clone().into_boxed_slice()));
    let auth = auth_data
        .as_ref()
        .map(|v| Box::leak(v.clone().into_boxed_slice()));
    let preloader = preloader_data
        .as_ref()
        .map(|v| Box::leak(v.clone().into_boxed_slice()));

    let invoker = state.get_qml_method_invoker();

    let tx = {
        let mut slot = state.device_tx.lock().unwrap();
        if slot.is_none() {
            *slot = Some(spawn_device_worker());
        }
        slot.as_ref().unwrap().clone()
    };

    let da: &'static [u8] = da.map(|s| &*s).unwrap_or(&[]);
    let auth: Option<&'static [u8]> = auth.map(|s| &*s);
    let preloader: Option<&'static [u8]> = preloader.map(|s| &*s);

    let generation = bump_connect_generation(&state.connect_generation);
    let connect_generation = Arc::clone(&state.connect_generation);

    let _ = tx.send(DeviceCommand::Connect(ConnectTask {
        generation,
        connect_generation,
        da,
        auth,
        preloader,
        invoker,
    }));
}

#[allow(clippy::too_many_arguments)]
pub fn connection_finished(
    state: &mut AppState,
    generation: i32,
    success: bool,
    message: String,
    hint: String,
    requires_reboot: bool,
    chip_name: String,
    chip_platform: String,
) {
    if state.connect_generation.load(Ordering::SeqCst) != generation {
        return;
    }

    state.connecting = false;
    state.connecting_changed();

    if success {
        state.connected = true;
        state.connected_changed();
        state.chip_name = chip_name;
        state.chip_name_changed();
        state.chip_platform = chip_platform;
        state.page = Page::Main as u8;
        state.page_changed();
        return;
    }

    state.log_error(&message);
    if requires_reboot {
        state.log_info(
            "Automatic reconnection skipped: hard reboot required before retrying (0x1D0C)",
        );
    }

    set_connection_error(state, message, hint, requires_reboot);

    if requires_reboot && state.page != Page::WaitConnection as u8 {
        state.page = Page::WaitConnection as u8;
        state.page_changed();
    }
}

pub fn disconnect_device(state: &mut AppState) {
    bump_connect_generation(&state.connect_generation);

    if let Some(tx) = state.device_tx.lock().unwrap().as_ref() {
        let _ = tx.send(DeviceCommand::Disconnect);
    }

    state.connected = false;
    state.connected_changed();
    state.connecting = false;
    state.connecting_changed();

    state.chip_name.clear();
    state.chip_name_changed();
    state.chip_platform.clear();
    state.device_name.clear();
    state.device_name_changed();

    state.da_file.clear();
    state.da_file_changed();
    state.auth_file.clear();
    state.auth_file_changed();
    state.preloader_file.clear();
    state.preloader_file_changed();

    clear_connection_error(state);

    state.active_slot.clear();
    state.active_slot_changed();

    state.log_info("Device disconnected");

    state.page = Page::Steps as u8;
    state.page_changed();
}

/// Tear down the session after a physical unplug. Keeps the DA/auth/preloader
/// file paths so a re-plug can reconnect without going through setup again.
/// Stays on the current page; only the manual Disconnect button navigates.
pub fn on_device_unplugged(state: &mut AppState) {
    bump_connect_generation(&state.connect_generation);

    if let Some(tx) = state.device_tx.lock().unwrap().as_ref() {
        let _ = tx.send(DeviceCommand::Disconnect);
    }

    state.connected = false;
    state.connected_changed();
    state.connecting = false;
    state.connecting_changed();

    state.chip_name.clear();
    state.chip_name_changed();
    state.chip_platform.clear();
    state.device_name.clear();
    state.device_name_changed();

    clear_connection_error(state);

    state.active_slot.clear();
    state.active_slot_changed();

    state.log_info("Device unplugged");
}

pub fn append_log(state: &mut AppState, message: String) {
    state.log_info(&message);
}

pub fn set_bootloader_lock(state: &mut AppState, unlock: bool) {
    if !state.connected {
        state.append_log("ERROR: No device connected".to_string());
        return;
    }

    let invoker = state.get_qml_method_invoker();

    let tx = match state.device_tx.lock().unwrap().as_ref() {
        Some(tx) => tx.clone(),
        None => {
            invoke_method!(
                invoker,
                "bootloaderLockFinished",
                false,
                "No device connection available".to_string()
            );
            return;
        }
    };

    let _ = tx.send(DeviceCommand::SetBootloaderLock { unlock, invoker });
}

pub fn read_partitions(state: &mut AppState, partitions: serde_json::Value, directory: String) {
    let targets: Vec<PartitionTarget> = match serde_json::from_value(partitions) {
        Ok(t) => t,
        Err(e) => {
            state.partition_progress(format!("ERROR: Failed to parse partitions: {e}"), -1);
            state.append_log(format!("ERROR: Failed to parse partitions: {e}"));
            return;
        }
    };

    let directory = umbrage::file_uri_to_path(&directory);

    if !state.connected {
        state.partition_progress("ERROR: No device connected".to_string(), -1);
        state.append_log("ERROR: No device connected".to_string());
        return;
    }

    if targets.is_empty() {
        state.partition_progress("ERROR: No partitions selected".to_string(), -1);
        state.append_log("ERROR: No partitions selected".to_string());
        return;
    }

    let log_invoker = state.get_qml_method_invoker();
    let progress_invokers: Vec<QmlMethodInvoker> = (0..targets.len())
        .map(|_| state.get_qml_method_invoker())
        .collect();

    let tx = { state.device_tx.lock().unwrap().clone() };
    let Some(tx) = tx else {
        state.partition_progress("ERROR: No device connection available".to_string(), -1);
        return;
    };

    let _ = tx.send(DeviceCommand::ReadPartitions {
        targets,
        directory,
        log_invoker,
        progress_invokers,
    });
}

pub fn write_partitions(state: &mut AppState, partitions: serde_json::Value) {
    let targets: Vec<PartitionTarget> = match serde_json::from_value(partitions) {
        Ok(t) => t,
        Err(e) => {
            state.partition_progress(format!("ERROR: Failed to parse partitions: {e}"), -1);
            state.append_log(format!("ERROR: Failed to parse partitions: {e}"));
            return;
        }
    };

    if !state.connected {
        state.partition_progress("ERROR: No device connected".to_string(), -1);
        state.append_log("ERROR: No device connected".to_string());
        return;
    }

    if targets.is_empty() {
        state.partition_progress("ERROR: No partitions selected".to_string(), -1);
        state.append_log("ERROR: No partitions selected".to_string());
        return;
    }

    let log_invoker = state.get_qml_method_invoker();
    let progress_invokers: Vec<QmlMethodInvoker> = (0..targets.len())
        .map(|_| state.get_qml_method_invoker())
        .collect();

    let tx = { state.device_tx.lock().unwrap().clone() };
    let Some(tx) = tx else {
        state.partition_progress("ERROR: No device connection available".to_string(), -1);
        return;
    };

    let _ = tx.send(DeviceCommand::WritePartitions {
        targets,
        log_invoker,
        progress_invokers,
    });
}

pub fn erase_partitions(state: &mut AppState, partitions: serde_json::Value) {
    let targets: Vec<PartitionTarget> = match serde_json::from_value(partitions) {
        Ok(t) => t,
        Err(e) => {
            let msg = format!("ERROR: Failed to parse partitions: {e}");
            state.append_log(msg.clone());
            state.partition_finished(false, msg);
            return;
        }
    };

    if !state.connected {
        let msg = "ERROR: No device connected".to_string();
        state.append_log(msg.clone());
        state.partition_finished(false, msg);
        return;
    }

    if targets.is_empty() {
        let msg = "ERROR: No partitions selected".to_string();
        state.append_log(msg.clone());
        state.partition_finished(false, msg);
        return;
    }

    let log_invoker = state.get_qml_method_invoker();
    let progress_invokers: Vec<QmlMethodInvoker> = (0..targets.len())
        .map(|_| state.get_qml_method_invoker())
        .collect();

    let tx = { state.device_tx.lock().unwrap().clone() };
    let Some(tx) = tx else {
        let msg = "ERROR: No device connection available".to_string();
        state.append_log(msg.clone());
        state.partition_finished(false, msg);
        return;
    };

    let _ = tx.send(DeviceCommand::ErasePartitions {
        targets,
        log_invoker,
        progress_invokers,
    });
}

pub fn run_read_write_operations(state: &mut AppState, operations: serde_json::Value) {
    let operations: Vec<RawOperation> = match serde_json::from_value(operations) {
        Ok(ops) => ops,
        Err(e) => {
            let msg = format!("ERROR: Failed to parse operations: {e}");
            state.append_log(msg.clone());
            state.read_write_finished(false, msg);
            return;
        }
    };

    if !state.connected {
        let msg = "ERROR: No device connected".to_string();
        state.append_log(msg.clone());
        state.read_write_finished(false, msg);
        return;
    }

    if operations.is_empty() {
        let msg = "ERROR: No operations queued".to_string();
        state.append_log(msg.clone());
        state.read_write_finished(false, msg);
        return;
    }

    let log_invoker = state.get_qml_method_invoker();
    let progress_invokers: Vec<QmlMethodInvoker> = (0..operations.len())
        .map(|_| state.get_qml_method_invoker())
        .collect();

    let tx = { state.device_tx.lock().unwrap().clone() };
    let Some(tx) = tx else {
        let msg = "ERROR: No device connection available".to_string();
        state.append_log(msg.clone());
        state.read_write_finished(false, msg);
        return;
    };

    let _ = tx.send(DeviceCommand::RunReadWriteOperations {
        operations,
        log_invoker,
        progress_invokers,
    });
}

pub fn request_partitions(state: &mut AppState) {
    if !state.connected {
        state.partitions_loaded(Vec::new());
        return;
    }

    let invoker = state.get_qml_method_invoker();

    let tx = match state.device_tx.lock().unwrap().as_ref() {
        Some(tx) => tx.clone(),
        None => {
            invoke_method!(invoker, "partitionsLoaded", Vec::<serde_json::Value>::new());
            return;
        }
    };

    let _ = tx.send(DeviceCommand::RequestPartitions { invoker });
}

fn reboot_to_mode_on_worker(
    dev: &mut penumbra_mtk::Device<'static, PortType>,
    bootmode: penumbra_mtk::BootMode,
    invoker: &QmlMethodInvoker,
) {
    let log = |msg: String| {
        invoke_method!(invoker, "appendLog", msg.clone());
        invoke_method!(invoker, "actionProgress", msg);
    };

    let action = format!("Reboot to {:#?} mode", bootmode);

    log(format!("[{action}] Acquiring device handle..."));
    log(format!(
        "[{action}] Device acquired: HW=0x{:04X}",
        dev.devinfo().hw_code(),
    ));

    log(format!("[{action}] Preparing..."));

    match dev.reboot(bootmode) {
        Ok(()) => {
            log(format!("[{action}] Device rebooted successfully."));
            log(
                "[NOTE] The device is now rebooting and may stop responding to commands."
                    .to_string(),
            );
            invoke_method!(
                invoker,
                "rebootToModeFinished",
                true,
                format!("Device rebooted to {bootmode:?} mode.")
            );
        }
        Err(e) => {
            let msg = format!(
                "Failed to reboot the device to {bootmode:?} mode: {e}. The device may not support this operation."
            );
            log(format!("[{action}] ERROR: {msg}"));
            invoke_method!(invoker, "rebootToModeFinished", false, msg);
        }
    }
}

pub fn reboot_to_mode(state: &mut AppState, bootmode: penumbra_mtk::BootMode) {
    if !state.connected {
        state.append_log("ERROR: No device connected".to_string());
        return;
    }

    let invoker = state.get_qml_method_invoker();

    let tx = match state.device_tx.lock().unwrap().as_ref() {
        Some(tx) => tx.clone(),
        None => {
            invoke_method!(
                invoker,
                "rebootToModeFinished",
                false,
                "No device connection available".to_string()
            );
            return;
        }
    };

    let _ = tx.send(DeviceCommand::RebootToMode { bootmode, invoker });
}

pub fn get_active_slot(state: &mut AppState) {
    let invoker = state.get_qml_method_invoker();

    let tx = { state.device_tx.lock().unwrap().clone() };
    let Some(tx) = tx else {
        state.active_slot_loaded(String::new());
        return;
    };

    let _ = tx.send(DeviceCommand::RequestGetActiveSlot { invoker });
}

fn set_active_slot_on_worker(
    dev: &mut penumbra_mtk::Device<'static, PortType>,
    slot: BootPartition,
    invoker: &QmlMethodInvoker,
) {
    let name = format!("{slot:?}");

    let log = |msg: String| {
        invoke_method!(invoker, "appendLog", msg.clone());
        invoke_method!(invoker, "actionProgress", msg);
    };

    log("[Switch slot] Acquiring device handle...".to_string());

    let mut bootctrl = match dev.get_bootctrl() {
        Ok(b) => b,
        Err(e) => {
            let msg = format!(
                "Failed to switch the active slot: {e}. The device may not support A/B slots."
            );
            log(format!("[Switch slot] ERROR: {msg}"));
            invoke_method!(invoker, "slotSwitchFinished", false, msg);
            return;
        }
    };

    if bootctrl.get_active_slot() == slot {
        log(format!("[Switch slot] Active slot is already {name}."));
        invoke_method!(
            invoker,
            "slotSwitchFinished",
            true,
            format!("Active slot is already {name}.")
        );
        return;
    }

    bootctrl.set_active_slot(slot);

    // Boot control sits at a fixed offset in misc.
    let bytes = bootctrl.as_bytes();
    let mut data = vec![0u8; OFFSET_SLOT_SUFFIX + bytes.len()];
    data[OFFSET_SLOT_SUFFIX..].copy_from_slice(bytes);

    if let Err(e) = dev.write_partition("misc", data.len() as u64, &data[..], |_, _| {}) {
        let msg = format!("Failed to write the boot control to 'misc': {e}.");
        log(format!("[Switch slot] ERROR: {msg}"));
        invoke_method!(invoker, "slotSwitchFinished", false, msg);
        return;
    }

    // get_bootctrl() serves a cached copy, so store the slot we just wrote;
    // otherwise the next toggle reads the old one and short-circuits above.
    dev.devinfo().set_bootctrl(bootctrl);

    log(format!("[Switch slot] Active slot set to {name}."));

    // Update the badge before ending the dialog's wait.
    invoke_method!(invoker, "activeSlotLoaded", name.clone());
    invoke_method!(
        invoker,
        "slotSwitchFinished",
        true,
        format!("Active slot set to {name}.")
    );
}

pub fn set_active_slot(state: &mut AppState, slot: BootPartition) {
    if !state.connected {
        state.append_log("ERROR: No device connected".to_string());
        return;
    }

    let invoker = state.get_qml_method_invoker();

    let tx = match state.device_tx.lock().unwrap().as_ref() {
        Some(tx) => tx.clone(),
        None => {
            invoke_method!(
                invoker,
                "slotSwitchFinished",
                false,
                "No device connection available".to_string()
            );
            return;
        }
    };

    let _ = tx.send(DeviceCommand::RequestSetActiveSlot { slot, invoker });
}

#[cfg(windows)]
fn is_mtk_device_present(ctx: &rusb::Context) -> bool {
    use rusb::UsbContext;
    let Ok(devices) = ctx.devices() else {
        return false;
    };
    devices.iter().any(|dev| {
        dev.device_descriptor().is_ok_and(|desc| {
            penumbra_mtk::port::KNOWN_PORTS
                .iter()
                .any(|&(vid, pid, _)| desc.vendor_id() == vid && desc.product_id() == pid)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{compute_transfer_progress, normalize_erase_progress};
    use std::sync::atomic::AtomicI64;

    #[test]
    fn normalize_erase_progress_keeps_xflash_byte_counts() {
        assert_eq!(
            normalize_erase_progress(512, 1024, Some(1024)),
            Some((512, 1024))
        );
        assert_eq!(
            normalize_erase_progress(2048, 1024, Some(1024)),
            Some((1024, 1024))
        );
    }

    #[test]
    fn normalize_erase_progress_scales_xml_percentages_to_bytes() {
        let four_gib = 4 * 1024 * 1024 * 1024;
        assert_eq!(
            normalize_erase_progress(50, 100, Some(four_gib)),
            Some((four_gib / 2, four_gib))
        );
        assert_eq!(
            normalize_erase_progress(120, 100, Some(four_gib)),
            Some((four_gib, four_gib))
        );
    }

    #[test]
    fn normalize_erase_progress_handles_zero_and_missing_size() {
        assert_eq!(normalize_erase_progress(0, 0, Some(4096)), Some((4096, 4096)));
        assert_eq!(normalize_erase_progress(50, 100, None), None);
        assert_eq!(normalize_erase_progress(50, 100, Some(0)), None);
    }

    #[test]
    fn compute_transfer_progress_tracks_batch_and_deduplicates_percent() {
        let pct_cell = AtomicI64::new(-1);
        assert_eq!(compute_transfer_progress(0, 2, &pct_cell, 0, 100), Some(0));
        assert_eq!(compute_transfer_progress(0, 2, &pct_cell, 0, 100), None);
        assert_eq!(
            compute_transfer_progress(0, 2, &pct_cell, 50, 100),
            Some(25)
        );
        assert_eq!(
            compute_transfer_progress(1, 2, &pct_cell, 50, 100),
            Some(75)
        );
        assert_eq!(
            compute_transfer_progress(1, 2, &pct_cell, 100, 100),
            Some(100)
        );
    }

    #[test]
    fn raw_operation_deserializes_erase_without_file() {
        let with_empty: super::RawOperation = serde_json::from_value(serde_json::json!({
            "action": "erase",
            "startAddress": "0x0",
            "endAddress": "0x1000",
            "file": ""
        }))
        .unwrap();
        assert_eq!(with_empty.action, "erase");
        assert_eq!(with_empty.start_address, "0x0");
        assert_eq!(with_empty.end_address, "0x1000");
        assert_eq!(with_empty.file, "");

        let omitted: super::RawOperation = serde_json::from_value(serde_json::json!({
            "action": "erase",
            "startAddress": "0x2000",
            "endAddress": "0x4000"
        }))
        .unwrap();
        assert_eq!(omitted.action, "erase");
        assert_eq!(omitted.start_address, "0x2000");
        assert_eq!(omitted.end_address, "0x4000");
        assert_eq!(omitted.file, "");
    }
}
