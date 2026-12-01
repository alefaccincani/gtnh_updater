#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_core::app::{
    Approval, ApprovalSource, Command, ConfirmationKind, Event, IdentityCheck, NightlyChannel,
    ProgressEvent, ProgressPhase, StartOptions, TxnId, TxnState, VersionChoice,
};
use std::collections::BTreeSet;

#[test]
fn start_options_default_to_interactive_without_cli_approvals() {
    let o = StartOptions::default();
    assert!(!o.headless);
    assert!(o.cli_approvals.is_empty());
}

#[test]
fn headless_options_turn_flags_into_cli_approval() {
    let o = StartOptions {
        headless: true,
        cli_approvals: BTreeSet::from([ConfirmationKind::UnverifiedArtifacts]),
    };
    let a = o.approval();
    assert_eq!(a.source(), ApprovalSource::CliFlags);
    assert!(
        a.acknowledged()
            .contains(&ConfirmationKind::UnverifiedArtifacts)
    );
    let interactive = StartOptions::default().approval();
    assert_eq!(interactive.source(), ApprovalSource::Interactive);
}

#[test]
fn commands_and_events_are_constructible_from_reexports_only() {
    let txn = TxnId::parse("6f1c2a4e-8b0d-4c3e-9a55-0d2f4e6a7b8c").unwrap();
    let commands = [
        Command::CheckNightly(NightlyChannel::Daily),
        Command::ResumeRollback {
            txn_id: txn,
            confirm_identity_mismatch: false,
        },
        Command::InspectTxn { txn_id: txn },
        Command::PlanUpdate {
            profile: gtnh_core::app::ProfileName::parse("server").unwrap(),
            to: VersionChoice::LatestStable,
        },
        Command::Approve {
            plan_id: gtnh_core::app::PlanId::new(1),
            approval: Approval::new(ApprovalSource::Interactive, BTreeSet::new()),
        },
    ];
    assert_eq!(commands.len(), 5);
    let pending = Event::PendingTransaction {
        txn_id: txn,
        state: TxnState::RollingBack,
        last_error: None,
        identity: IdentityCheck::PathChanged,
    };
    assert!(matches!(
        pending,
        Event::PendingTransaction {
            identity: IdentityCheck::PathChanged,
            ..
        }
    ));
    let progress = Event::Progress(ProgressEvent::new(ProgressPhase::Download, 10, Some(100)));
    assert!(matches!(progress, Event::Progress(p) if p.done() == 10 && p.total() == Some(100)));
}

#[test]
fn identity_mismatch_requires_confirmation() {
    assert!(!IdentityCheck::Matches.requires_confirmation());
    for c in [
        IdentityCheck::PathChanged,
        IdentityCheck::InstanceIdChanged,
        IdentityCheck::MarkerMissing,
    ] {
        assert!(c.requires_confirmation(), "U7: {c:?}");
    }
}
