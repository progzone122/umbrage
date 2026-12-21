use penumbra_mtk::error::{BrPlError, ConnectionError, Error};
use umbrage::connection::{
    AUTH_ALREADY_EXECUTED_HINT, AutoReconnectAction, ReconnectContext, classify_connection_error,
    decide_auto_reconnect, is_cmd_exec_more_than_once,
};

#[test]
fn recognizes_0x1d0c_as_hard_reboot_required() {
    let err = Error::from(BrPlError::from_code(0x1D0C));

    assert!(is_cmd_exec_more_than_once(&err));

    let info = classify_connection_error("Init failed", &err);
    assert!(info.requires_hard_reboot);
    assert_eq!(info.user_hint, Some(AUTH_ALREADY_EXECUTED_HINT));
    assert!(info.raw_message.starts_with("Init failed: "));
    assert!(info.raw_message.contains("0x1d0c"));
}

#[test]
fn does_not_flag_other_brpl_or_transport_errors() {
    let cases = [
        Error::from(BrPlError::from_code(0x7024)),
        Error::from(BrPlError::from_code(0x7017)),
        Error::from(BrPlError::from_code(0x1D0D)),
        Error::Timeout,
        Error::from(ConnectionError::PortNotFound),
    ];

    for err in cases {
        assert!(!is_cmd_exec_more_than_once(&err));
        let info = classify_connection_error("Init failed", &err);
        assert!(!info.requires_hard_reboot);
        assert_eq!(info.user_hint, None);
    }
}

#[test]
fn decides_auto_reconnect_action() {
    let base = ReconnectContext {
        device_present: true,
        connected: false,
        connecting: false,
        on_main_page: true,
        requires_hard_reboot: false,
    };

    assert_eq!(decide_auto_reconnect(base), AutoReconnectAction::Reconnect);

    assert_eq!(
        decide_auto_reconnect(ReconnectContext {
            requires_hard_reboot: true,
            ..base
        }),
        AutoReconnectAction::SkipHardRebootRequired
    );

    for ctx in [
        ReconnectContext {
            device_present: false,
            ..base
        },
        ReconnectContext {
            connected: true,
            ..base
        },
        ReconnectContext {
            connecting: true,
            ..base
        },
        ReconnectContext {
            on_main_page: false,
            ..base
        },
        ReconnectContext {
            on_main_page: false,
            requires_hard_reboot: true,
            ..base
        },
    ] {
        assert_eq!(decide_auto_reconnect(ctx), AutoReconnectAction::Ignore);
    }
}
