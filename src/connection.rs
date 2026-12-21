use penumbra_mtk::error::{BrPlError, BrPlErrorKind, Error};

pub const AUTH_ALREADY_EXECUTED_HINT: &str = "The AUTH command has already been executed and cannot be repeated. Please perform a hard reboot of your device before trying again.";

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

pub fn classify_connection_error(stage: &str, err: &Error) -> ConnectionErrorInfo {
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

pub fn decide_auto_reconnect(ctx: ReconnectContext) -> AutoReconnectAction {
    if !ctx.device_present || ctx.connected || ctx.connecting || !ctx.on_main_page {
        return AutoReconnectAction::Ignore;
    }

    if ctx.requires_hard_reboot {
        return AutoReconnectAction::SkipHardRebootRequired;
    }

    AutoReconnectAction::Reconnect
}
