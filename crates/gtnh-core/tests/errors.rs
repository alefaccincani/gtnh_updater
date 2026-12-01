#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_core::app::error::{
    ConfigError, CoreError, ErrorKind, FsError, FsOp, HttpError, IntegrityError, PlatformError,
    RecoveryError, SafeUrl, TxnError,
};
use gtnh_core::app::{DomainError, Phase, Timestamp, TxnState};
use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;

fn io_err(kind: io::ErrorKind) -> FsError {
    FsError::from_io(
        FsOp::Rename,
        PathBuf::from("/srv/mods"),
        io::Error::from(kind),
    )
}

#[test]
fn fs_errors_are_classified_from_io_kinds() {
    assert!(matches!(
        io_err(io::ErrorKind::CrossesDevices),
        FsError::CrossDevice { .. }
    ));
    assert!(matches!(
        io_err(io::ErrorKind::StorageFull),
        FsError::DiskFull { .. }
    ));
    assert!(matches!(
        io_err(io::ErrorKind::PermissionDenied),
        FsError::Io { .. }
    ));
}

#[cfg(windows)]
#[test]
fn windows_sharing_violation_is_retryable() {
    let e = FsError::from_io(
        FsOp::Rename,
        PathBuf::from("C:\\x"),
        io::Error::from_raw_os_error(32),
    );
    assert!(matches!(e, FsError::SharingViolation { .. }));
    assert!(CoreError::from(e).is_retryable());
}

#[test]
fn safe_url_drops_query_and_fragment() {
    let url = SafeUrl::new("https://api.github.com/repos/x/releases?access_token=secret#frag");
    assert_eq!(url.as_str(), "https://api.github.com/repos/x/releases");
    let e = HttpError::Status { url, code: 503 };
    assert!(!e.to_string().contains("secret"));
}

fn samples() -> Vec<CoreError> {
    vec![
        io_err(io::ErrorKind::PermissionDenied).into(),
        io_err(io::ErrorKind::CrossesDevices).into(),
        io_err(io::ErrorKind::StorageFull).into(),
        HttpError::Timeout {
            url: SafeUrl::new("https://x"),
        }
        .into(),
        HttpError::Status {
            url: SafeUrl::new("https://x"),
            code: 404,
        }
        .into(),
        HttpError::Status {
            url: SafeUrl::new("https://x"),
            code: 502,
        }
        .into(),
        HttpError::Connect {
            url: SafeUrl::new("https://x"),
        }
        .into(),
        HttpError::HtmlInsteadOfBinary {
            url: SafeUrl::new("https://x"),
        }
        .into(),
        HttpError::Body {
            url: SafeUrl::new("https://x"),
        }
        .into(),
        IntegrityError::Mismatch {
            artifact: "pack.zip".into(),
            expected: "a".into(),
            actual: "b".into(),
        }
        .into(),
        IntegrityError::HashUnavailable {
            artifact: "pack.zip".into(),
            after_retries: 3,
        }
        .into(),
        TxnError::Locked.into(),
        TxnError::Op {
            seq: 4,
            source: io_err(io::ErrorKind::PermissionDenied),
        }
        .into(),
        RecoveryError::IdentityMismatch {
            expected: PathBuf::from("/a"),
            found: Some(PathBuf::from("/b")),
            instance_id_matches: true,
        }
        .into(),
        ConfigError::UnsupportedSchemaVersion { found: 9 }.into(),
        PlatformError::InstanceRunning.into(),
        PlatformError::InsufficientSpace {
            needed: 10,
            available: 1,
            mount: PathBuf::from("/"),
        }
        .into(),
        CoreError::from(DomainError::InvalidPlan { reason: "x" }),
    ]
}

#[test]
fn error_codes_are_stable_and_unique() {
    let all = samples();
    let codes: BTreeSet<&str> = all.iter().map(CoreError::code).collect();
    assert_eq!(
        codes.len(),
        all.len() - 1,
        "Status 404 e 502 condividono il codice http.status"
    );
    assert!(codes.iter().all(|c| {
        c.contains('.')
            && c.chars()
                .all(|ch| ch.is_ascii_lowercase() || ch == '.' || ch == '_')
    }));
}

#[test]
fn error_kinds_route_to_ui_categories() {
    let e: CoreError = io_err(io::ErrorKind::PermissionDenied).into();
    assert_eq!(e.kind(), ErrorKind::Filesystem);
    assert_eq!(
        CoreError::from(PlatformError::InstanceRunning).kind(),
        ErrorKind::Platform
    );
    assert_eq!(
        CoreError::from(TxnError::Locked).kind(),
        ErrorKind::Transaction
    );
}

#[test]
fn only_transient_errors_are_retryable() {
    let retry = |e: CoreError| e.is_retryable();
    assert!(retry(
        HttpError::Timeout {
            url: SafeUrl::new("https://x")
        }
        .into()
    ));
    assert!(
        retry(
            HttpError::Status {
                url: SafeUrl::new("https://x"),
                code: 502
            }
            .into()
        ),
        "U1: 5xx → retry"
    );
    assert!(!retry(
        HttpError::Status {
            url: SafeUrl::new("https://x"),
            code: 404
        }
        .into()
    ));
    assert!(!retry(
        IntegrityError::Mismatch {
            artifact: "p".into(),
            expected: "a".into(),
            actual: "b".into()
        }
        .into()
    ));
    assert!(!retry(io_err(io::ErrorKind::PermissionDenied).into()));
}

#[test]
fn user_facing_error_keeps_code_message_and_hint() {
    let e: CoreError = PlatformError::InstanceRunning.into();
    let u = e.to_user();
    assert_eq!(u.kind, ErrorKind::Platform);
    assert_eq!(u.code, "platform.instance_running");
    assert!(!u.message.is_empty());
    assert!(u.hint.is_some());
}

#[test]
fn transaction_error_record_carries_code_detail_and_os_code() {
    let io = io::Error::from_raw_os_error(13);
    let e: CoreError = TxnError::Op {
        seq: 7,
        source: FsError::from_io(FsOp::Write, PathBuf::from("/srv/x"), io),
    }
    .into();
    let record = e
        .to_record(
            Timestamp::from_unix_millis(1),
            TxnState::RollingBack,
            Some(Phase::Apply),
            Some(7),
        )
        .unwrap();
    assert_eq!(record.kind(), "txn.op");
    assert_eq!(record.op_seq(), Some(7));
    assert!(
        record.detail().contains("/srv/x"),
        "la catena delle cause è conservata: {}",
        record.detail()
    );
}
