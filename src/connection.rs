use std::time::{Duration, Instant};

use penumbra_mtk::error::{BrPlError, BrPlErrorKind, Error, XFlashError, XFlashErrorKind};
use penumbra_mtk::port::{ConnectionType, MtkPort, PortBackend, PortLocation, PortType};

pub const AUTH_ALREADY_EXECUTED_HINT: &str = "The AUTH command has already been executed and cannot be repeated. Please perform a hard reboot of your device before trying again.";
pub const DA_MODE_FAILED_STAGE: &str = "DA mode failed";
pub const DAA_VERIFICATION_FAILED_HINT: &str = "DAA signature verification failed. Select a matching auth file or signed DA for this device, or reconnect the device directly in BROM mode.";
pub const BRPL_DA_IMAGE_SIG_VERIFY_FAIL: u16 = 0x2001;
pub const MAX_REENUMERATION_RETRIES: usize = 1;
pub const INITIAL_PORT_POLL_INTERVAL: Duration = Duration::from_millis(250);
pub const REENUMERATION_POLL_INTERVAL: Duration = Duration::from_millis(100);
pub const REENUMERATION_DISCONNECT_TIMEOUT: Duration = Duration::from_secs(5);
pub const REENUMERATION_APPEAR_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionErrorInfo {
    pub raw_message: String,
    pub user_hint: Option<&'static str>,
    pub requires_hard_reboot: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoReconnectAction {
    Reconnect,
    SkipHardRebootRequired,
    Ignore,
}

#[derive(Debug, Clone, Copy)]
pub struct ReconnectContext {
    pub device_present: bool,
    pub connected: bool,
    pub connecting: bool,
    pub on_main_page: bool,
    pub requires_hard_reboot: bool,
}

pub fn is_cmd_exec_more_than_once(err: &Error) -> bool {
    matches!(
        err,
        Error::BrPl(BrPlError {
            kind: BrPlErrorKind::CmdExecMoreThanOnce,
            ..
        })
    )
}

pub fn is_send_da_daa_error(stage: &str, err: &Error) -> bool {
    stage == DA_MODE_FAILED_STAGE
        && matches!(
            err,
            Error::BrPl(
                BrPlError {
                    code: BRPL_DA_IMAGE_SIG_VERIFY_FAIL,
                    ..
                } | BrPlError {
                    kind: BrPlErrorKind::DaaSigVfyFailed,
                    ..
                }
            )
        )
}

pub fn classify_connection_error(stage: &str, err: &Error) -> ConnectionErrorInfo {
    if is_send_da_daa_error(stage, err) {
        let raw_message = match err {
            Error::BrPl(BrPlError {
                kind: BrPlErrorKind::Unknown,
                code,
            }) => format!(
                "{stage}: Preloader/Brom error: SEC: DAA signature verification failed (code: {code:#06x})"
            ),
            _ => format!("{stage}: {err}"),
        };

        return ConnectionErrorInfo {
            raw_message,
            user_hint: Some(DAA_VERIFICATION_FAILED_HINT),
            requires_hard_reboot: false,
        };
    }

    let raw_message = format!("{stage}: {err}");
    if is_cmd_exec_more_than_once(err) {
        return ConnectionErrorInfo {
            raw_message,
            user_hint: Some(AUTH_ALREADY_EXECUTED_HINT),
            requires_hard_reboot: true,
        };
    }

    ConnectionErrorInfo {
        raw_message,
        user_hint: None,
        requires_hard_reboot: false,
    }
}

pub fn is_unknown_error(err: &Error) -> bool {
    matches!(
        err,
        Error::BrPl(BrPlError {
            kind: BrPlErrorKind::Unknown,
            ..
        }) | Error::XFlash(XFlashError {
            kind: XFlashErrorKind::Unknown,
            ..
        })
    )
}

pub fn should_retry_after_reenumeration(err: &Error) -> bool {
    is_unknown_error(err)
        || matches!(
            err,
            Error::BrPl(BrPlError {
                code: BRPL_DA_IMAGE_SIG_VERIFY_FAIL,
                ..
            })
        )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortIdentity {
    pub port_name: String,
    pub conn_type: ConnectionType,
    pub location: Option<PortLocation>,
}

impl PortIdentity {
    pub fn from_port<P: MtkPort>(port: &P) -> Self {
        Self {
            port_name: port.get_port_name(),
            conn_type: port.connection_type(),
            location: port.location(),
        }
    }

    pub fn is_same_session(&self, other: &Self) -> bool {
        if self.conn_type != other.conn_type || self.port_name != other.port_name {
            return false;
        }

        match (self.location, other.location) {
            (Some(a), Some(b)) => a == b,
            // Treat missing location info (for instance a transient query failure
            // on a disconnecting Windows device) as the same session until actual
            // bus disappearance or VID:PID change is observed.
            _ => true,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReenumerationTimeouts {
    pub poll_interval: Duration,
    pub disconnect_timeout: Duration,
    pub appear_timeout: Duration,
}

impl Default for ReenumerationTimeouts {
    fn default() -> Self {
        Self {
            poll_interval: REENUMERATION_POLL_INTERVAL,
            disconnect_timeout: REENUMERATION_DISCONNECT_TIMEOUT,
            appear_timeout: REENUMERATION_APPEAR_TIMEOUT,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReenumerationOutcome<P> {
    Reconnected(P),
    Cancelled,
    DisconnectTimeout,
    AppearTimeout,
}

pub trait PortProber {
    type Port;

    fn find_device(&mut self) -> Result<Option<(PortIdentity, Self::Port)>, Error>;
    fn open_port(&mut self, port: &mut Self::Port) -> Result<(), Error>;
    fn find_and_open(&mut self) -> Result<Option<Self::Port>, Error>;
}

pub struct AutoPortProber;

impl PortProber for AutoPortProber {
    type Port = PortType;

    fn find_device(&mut self) -> Result<Option<(PortIdentity, Self::Port)>, Error> {
        PortType::find_device(None, None, PortBackend::Auto)
            .map(|opt| opt.map(|p| (PortIdentity::from_port(&p), p)))
    }

    fn open_port(&mut self, port: &mut Self::Port) -> Result<(), Error> {
        port.open()
    }

    fn find_and_open(&mut self) -> Result<Option<Self::Port>, Error> {
        PortType::find_and_open(None, None, PortBackend::Auto)
    }
}

pub fn wait_for_reenumeration_with<P: PortProber>(
    prev: &PortIdentity,
    timeouts: ReenumerationTimeouts,
    prober: &mut P,
    mut is_cancelled: impl FnMut() -> bool,
    mut on_log: impl FnMut(String),
) -> ReenumerationOutcome<P::Port> {
    let disconnect_start = Instant::now();
    loop {
        if is_cancelled() {
            return ReenumerationOutcome::Cancelled;
        }

        match prober.find_device() {
            Ok(None) => {
                on_log(
                    "USB disconnect detected, waiting for device to re-enumerate...".to_string(),
                );
                break;
            }
            Ok(Some((cand_id, mut candidate))) => {
                if !prev.is_same_session(&cand_id) {
                    match prober.open_port(&mut candidate) {
                        Ok(()) => return ReenumerationOutcome::Reconnected(candidate),
                        Err(err) => {
                            on_log(format!(
                                "Re-enumerated port detected ({}), waiting for it to become ready: {err}",
                                cand_id.port_name
                            ));
                            drop(candidate);
                            break;
                        }
                    }
                }
                // Drop candidate before sleeping so backends like LibUsbMTKPort on
                // Windows do not keep an open DeviceHandle across the poll delay.
                drop(candidate);
            }
            Err(err) => {
                on_log(format!(
                    "Port scan error while waiting for disconnect: {err}"
                ));
            }
        }

        if disconnect_start.elapsed() >= timeouts.disconnect_timeout {
            return ReenumerationOutcome::DisconnectTimeout;
        }

        std::thread::sleep(timeouts.poll_interval);
    }

    let appear_start = Instant::now();
    loop {
        if is_cancelled() {
            return ReenumerationOutcome::Cancelled;
        }

        match prober.find_and_open() {
            Ok(Some(port)) => return ReenumerationOutcome::Reconnected(port),
            Ok(None) => {}
            Err(err) => {
                on_log(format!(
                    "Port scan error while waiting for re-enumeration: {err}"
                ));
            }
        }

        if appear_start.elapsed() >= timeouts.appear_timeout {
            return ReenumerationOutcome::AppearTimeout;
        }

        std::thread::sleep(timeouts.poll_interval);
    }
}

pub fn wait_for_reenumeration(
    prev: &PortIdentity,
    timeouts: ReenumerationTimeouts,
    is_cancelled: impl FnMut() -> bool,
    on_log: impl FnMut(String),
) -> ReenumerationOutcome<PortType> {
    wait_for_reenumeration_with(prev, timeouts, &mut AutoPortProber, is_cancelled, on_log)
}

pub fn decide_auto_reconnect(ctx: ReconnectContext) -> AutoReconnectAction {
    if !ctx.device_present || ctx.connected || ctx.connecting || !ctx.on_main_page {
        return AutoReconnectAction::Ignore;
    }

    if ctx.requires_hard_reboot {
        return AutoReconnectAction::SkipHardRebootRequired;
    }

    AutoReconnectAction::Reconnect
}
