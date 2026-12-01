#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_core::app::error::{
    ConfigError, CoreError, ErrorKind, FsError, FsOp, HttpError, IntegrityError, PlatformError,
    RecoveryError, SafeUrl, TxnError,
};
use gtnh_core::app::{
    ConfirmationKind, DomainError, JournalReason, Phase, PlanReason, RelPath, Timestamp, TxnId,
    TxnState, ValidationError,
};
use gtnh_domain::txn::TxnEvent;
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
        CoreError::from(DomainError::InvalidPlan {
            reason: PlanReason::NoOperations,
        }),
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

#[test]
fn safe_url_removes_userinfo() {
    let cases = [
        (
            "https://user:s3cret@example.com/a?token=1#f",
            "https://example.com/a",
        ),
        ("https://user@example.com/a", "https://example.com/a"),
        ("https://user:p@ss@example.com/a", "https://example.com/a"),
        // Revisione finale M2 (F3): una password con `/` non codificato sposta la fine
        // apparente dell'authority. La redazione è fail-closed: si toglie tutto fino
        // all'ultimo `@` prima della query, anche quando `@` sta nel percorso.
        (
            "https://user:pa/ss@host.example/x.zip",
            "https://host.example/x.zip",
        ),
        ("user:pa/ss@host.example/x", "host.example/x"),
        ("https://h/a@b", "https://b"),
        ("https://h/a@b?x=1", "https://b"),
        ("https://h?x@y", "https://h"),
        ("user:pass@example.com/a", "example.com/a"),
        ("https://example.com", "https://example.com"),
    ];
    for (raw, expected) in cases {
        assert_eq!(SafeUrl::new(raw).as_str(), expected, "input: {raw}");
    }
}

#[test]
fn safe_url_percent_encodes_control_characters() {
    assert_eq!(
        SafeUrl::new("https://ex.com/a\n\u{1b}[31mX").as_str(),
        "https://ex.com/a%0A%1B[31mX"
    );
    assert_eq!(
        SafeUrl::new("https://ex.com/\u{7f}\u{85}").as_str(),
        "https://ex.com/%7F%C2%85"
    );
}

#[test]
fn domain_errors_have_distinct_stable_codes() {
    let path = || RelPath::parse("mods/a.jar").unwrap();
    let cases: Vec<(DomainError, &str)> = vec![
        (ValidationError::NotNightly.into(), "domain.validation"),
        (
            DomainError::UnprotectedOp {
                path: path(),
                seq: Some(3),
            },
            "domain.unprotected_op",
        ),
        (
            DomainError::ReservedPath { path: path() },
            "domain.reserved_path",
        ),
        (
            DomainError::InvalidPlan {
                reason: PlanReason::NoOperations,
            },
            "domain.invalid_plan",
        ),
        (
            DomainError::PlanNotApprovable {
                missing: vec![ConfirmationKind::UnverifiedArtifacts],
            },
            "domain.plan_not_approvable",
        ),
        (
            DomainError::InvalidTransition {
                from: TxnState::Created,
                event: TxnEvent::Commit,
            },
            "domain.invalid_transition",
        ),
        (
            DomainError::InvalidJournal {
                reason: JournalReason::SeqGap,
                seq: None,
            },
            "domain.invalid_journal",
        ),
    ];
    for (domain, code) in cases {
        let core = CoreError::from(domain);
        assert_eq!(core.code(), code);
        let record = core
            .to_record(
                Timestamp::from_unix_millis(1),
                TxnState::Created,
                None,
                None,
            )
            .unwrap();
        assert_eq!(record.kind(), code);
    }
}

#[test]
fn retryable_and_recoverable_are_separate_flags() {
    let identity: CoreError = RecoveryError::IdentityMismatch {
        expected: PathBuf::from("/a"),
        found: None,
        instance_id_matches: false,
    }
    .into();
    let u = identity.to_user();
    assert!(!u.retryable, "IdentityMismatch non si ritenta da solo");
    assert!(u.recoverable, "IdentityMismatch ha un'azione dell'utente");
    assert!(u.hint.is_some());

    let timeout = CoreError::from(HttpError::Timeout {
        url: SafeUrl::new("https://x"),
    })
    .to_user();
    assert!(timeout.retryable && timeout.recoverable);

    let not_found = CoreError::from(HttpError::Status {
        url: SafeUrl::new("https://x"),
        code: 404,
    })
    .to_user();
    assert!(!not_found.retryable && !not_found.recoverable);

    let locked = CoreError::from(TxnError::Locked).to_user();
    assert!(!locked.retryable && locked.recoverable);

    let validation = CoreError::from(ValidationError::NotNightly).to_user();
    assert!(!validation.retryable && !validation.recoverable);
}

#[test]
fn retryable_implies_recoverable_for_every_sample() {
    for e in samples() {
        let u = e.to_user();
        assert!(
            !u.retryable || u.recoverable,
            "{} è ritentabile ma non recuperabile",
            u.code
        );
    }
}

#[test]
fn recovery_conflicts_suggest_inspecting_the_transaction() {
    let e: CoreError = RecoveryError::Conflict {
        txn_id: TxnId::parse("6f1c2a4e-8b0d-4c3e-9a55-0d2f4e6a7b8c").unwrap(),
        seq: 2,
        path: RelPath::parse("mods/a.jar").unwrap(),
    }
    .into();
    let u = e.to_user();
    assert!(u.hint.is_some());
    assert!(u.recoverable);
    assert!(!u.retryable);
}
