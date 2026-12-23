use std::collections::VecDeque;
use std::time::Duration;

use penumbra_mtk::error::{
    BrPlError, BrPlErrorKind, ConnectionError, Error, ProtocolError, XFlashError, XmlError,
};
use penumbra_mtk::port::{ConnectionType, PortLocation};
use umbrage::connection::{
    classify_connection_error, decide_auto_reconnect, is_cmd_exec_more_than_once, is_unknown_error,
    should_retry_after_reenumeration, wait_for_reenumeration_with, AutoReconnectAction,
    PortIdentity, PortProber, ReconnectContext, ReenumerationOutcome, ReenumerationTimeouts,
    AUTH_ALREADY_EXECUTED_HINT,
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct FakePort {
    id: &'static str,
}

struct FakeProber {
    find_results: VecDeque<Result<Option<(PortIdentity, FakePort)>, Error>>,
    find_default: Option<(PortIdentity, FakePort)>,
    open_results: VecDeque<Result<(), Error>>,
    open_calls: Vec<&'static str>,
    find_and_open_results: VecDeque<Result<Option<FakePort>, Error>>,
}

impl FakeProber {
    fn new() -> Self {
        Self {
            find_results: VecDeque::new(),
            find_default: None,
            open_results: VecDeque::new(),
            open_calls: Vec::new(),
            find_and_open_results: VecDeque::new(),
        }
    }
}

impl PortProber for FakeProber {
    type Port = FakePort;

    fn find_device(&mut self) -> Result<Option<(PortIdentity, Self::Port)>, Error> {
        self.find_results
            .pop_front()
            .unwrap_or_else(|| Ok(self.find_default.clone()))
    }

    fn open_port(&mut self, port: &mut Self::Port) -> Result<(), Error> {
        self.open_calls.push(port.id);
        self.open_results.pop_front().unwrap_or(Ok(()))
    }

    fn find_and_open(&mut self) -> Result<Option<Self::Port>, Error> {
        self.find_and_open_results.pop_front().unwrap_or(Ok(None))
    }
}

fn fast_timeouts() -> ReenumerationTimeouts {
    ReenumerationTimeouts {
        poll_interval: Duration::from_millis(1),
        disconnect_timeout: Duration::from_millis(25),
        appear_timeout: Duration::from_millis(25),
    }
}

#[test]
fn recognizes_0x2001_and_unknown_errors_for_reenumeration() {
    let err_2001 = Error::from(BrPlError::from_code(0x2001));
    assert!(is_unknown_error(&err_2001));
    assert!(should_retry_after_reenumeration(&err_2001));

    // Stay resilient if Penumbra adds a named BrPlErrorKind variant for 0x2001 later.
    let named_2001 = Error::BrPl(BrPlError {
        kind: BrPlErrorKind::DaOverlap,
        code: 0x2001,
    });
    assert!(!is_unknown_error(&named_2001));
    assert!(should_retry_after_reenumeration(&named_2001));

    for err in [
        Error::from(BrPlError::from_code(0x3042)),
        Error::from(XFlashError::from_code(0xFFFFFFFF)),
        Error::from(XFlashError::from_code(0xC0990001)),
    ] {
        assert!(is_unknown_error(&err));
        assert!(should_retry_after_reenumeration(&err));
    }
}

#[test]
fn excludes_xml_unknown_and_known_actionable_errors() {
    let cases = [
        Error::Xml(XmlError::from_message(b"Some vendor XML error")),
        Error::from(BrPlError::from_code(0x1D0C)),
        Error::from(BrPlError::from_code(0x7017)),
        Error::from(BrPlError::from_code(0x7024)),
        Error::from(BrPlError::from_code(0x1D0D)),
        Error::Timeout,
        Error::from(ConnectionError::PortNotFound),
        Error::from(ProtocolError::PreloaderNeeded),
    ];

    for err in cases {
        assert!(!is_unknown_error(&err));
        assert!(!should_retry_after_reenumeration(&err));
    }
}

#[test]
fn compares_usb_port_session_identity() {
    let loc_14 = PortLocation::new(1, &[2, 3], Some(14));
    let loc_15 = PortLocation::new(1, &[2, 3], Some(15));

    let preloader = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(loc_14),
    };
    assert!(preloader.is_same_session(&preloader.clone()));

    let win_brom = PortIdentity {
        port_name: "USB 0E8D:0003 (libusb)".to_string(),
        conn_type: ConnectionType::Brom,
        location: Some(loc_14),
    };
    let win_preloader = PortIdentity {
        port_name: "USB 0E8D:2000 (libusb)".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(loc_14),
    };
    assert!(!win_preloader.is_same_session(&win_brom));

    let same_pid_new_session = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(loc_15),
    };
    assert!(!preloader.is_same_session(&same_pid_new_session));

    let degraded_location = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: None,
    };
    assert!(preloader.is_same_session(&degraded_location));
}

#[test]
fn waits_for_disconnect_before_opening_reenumerated_port() {
    let prev = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(PortLocation::new(1, &[1], Some(10))),
    };
    let mut prober = FakeProber::new();
    prober
        .find_results
        .push_back(Ok(Some((prev.clone(), FakePort { id: "old-1" }))));
    prober
        .find_results
        .push_back(Ok(Some((prev.clone(), FakePort { id: "old-2" }))));
    prober.find_results.push_back(Ok(None));
    prober.find_and_open_results.push_back(Ok(None));
    prober
        .find_and_open_results
        .push_back(Ok(Some(FakePort { id: "brom" })));

    let outcome =
        wait_for_reenumeration_with(&prev, fast_timeouts(), &mut prober, || false, |_| {});
    assert_eq!(
        outcome,
        ReenumerationOutcome::Reconnected(FakePort { id: "brom" })
    );
    assert!(prober.open_calls.is_empty());
}

#[test]
fn opens_immediately_when_reenumeration_completes_between_polls() {
    let prev = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(PortLocation::new(1, &[1], Some(10))),
    };
    let brom = PortIdentity {
        port_name: "USB 0E8D:0003".to_string(),
        conn_type: ConnectionType::Brom,
        location: Some(PortLocation::new(1, &[1], Some(11))),
    };
    let mut prober = FakeProber::new();
    prober
        .find_results
        .push_back(Ok(Some((brom, FakePort { id: "brom" }))));
    prober.open_results.push_back(Ok(()));

    let outcome =
        wait_for_reenumeration_with(&prev, fast_timeouts(), &mut prober, || false, |_| {});
    assert_eq!(
        outcome,
        ReenumerationOutcome::Reconnected(FakePort { id: "brom" })
    );
    assert_eq!(prober.open_calls, vec!["brom"]);
}

#[test]
fn falls_back_to_phase_b_when_early_open_fails_transiently() {
    let prev = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(PortLocation::new(1, &[1], Some(10))),
    };
    let brom = PortIdentity {
        port_name: "USB 0E8D:0003".to_string(),
        conn_type: ConnectionType::Brom,
        location: Some(PortLocation::new(1, &[1], Some(11))),
    };
    let mut prober = FakeProber::new();
    prober
        .find_results
        .push_back(Ok(Some((brom, FakePort { id: "brom-busy" }))));
    prober
        .open_results
        .push_back(Err(ConnectionError::OpenFailed("busy".into()).into()));
    prober.find_and_open_results.push_back(Ok(None));
    prober
        .find_and_open_results
        .push_back(Ok(Some(FakePort { id: "brom-ready" })));

    let outcome =
        wait_for_reenumeration_with(&prev, fast_timeouts(), &mut prober, || false, |_| {});
    assert_eq!(
        outcome,
        ReenumerationOutcome::Reconnected(FakePort { id: "brom-ready" })
    );
    assert_eq!(prober.open_calls, vec!["brom-busy"]);
}

#[test]
fn times_out_when_device_never_disconnects() {
    let prev = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(PortLocation::new(1, &[1], Some(10))),
    };
    let mut prober = FakeProber::new();
    prober.find_default = Some((prev.clone(), FakePort { id: "old" }));

    let outcome =
        wait_for_reenumeration_with(&prev, fast_timeouts(), &mut prober, || false, |_| {});
    assert_eq!(outcome, ReenumerationOutcome::DisconnectTimeout);
    assert!(prober.open_calls.is_empty());
}

#[test]
fn times_out_when_device_disconnects_and_never_reappears() {
    let prev = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(PortLocation::new(1, &[1], Some(10))),
    };
    let mut prober = FakeProber::new();
    prober.find_results.push_back(Ok(None));

    let outcome =
        wait_for_reenumeration_with(&prev, fast_timeouts(), &mut prober, || false, |_| {});
    assert_eq!(outcome, ReenumerationOutcome::AppearTimeout);
}

#[test]
fn aborts_immediately_on_cancellation() {
    let prev = PortIdentity {
        port_name: "USB 0E8D:2000".to_string(),
        conn_type: ConnectionType::Preloader,
        location: Some(PortLocation::new(1, &[1], Some(10))),
    };

    let mut prober_a = FakeProber::new();
    prober_a.find_default = Some((prev.clone(), FakePort { id: "old" }));
    let mut checks_a = 0;
    let outcome_a = wait_for_reenumeration_with(
        &prev,
        fast_timeouts(),
        &mut prober_a,
        || {
            checks_a += 1;
            checks_a >= 2
        },
        |_| {},
    );
    assert_eq!(outcome_a, ReenumerationOutcome::Cancelled);

    let mut prober_b = FakeProber::new();
    prober_b.find_results.push_back(Ok(None));
    let mut checks_b = 0;
    let outcome_b = wait_for_reenumeration_with(
        &prev,
        fast_timeouts(),
        &mut prober_b,
        || {
            checks_b += 1;
            checks_b >= 2
        },
        |_| {},
    );
    assert_eq!(outcome_b, ReenumerationOutcome::Cancelled);
}
