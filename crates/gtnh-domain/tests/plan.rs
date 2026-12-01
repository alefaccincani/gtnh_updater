#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::DomainError;
use gtnh_domain::channel::{Channel, NightlyChannel};
use gtnh_domain::error::{HistoryEntryReason, PlanReason};
use gtnh_domain::ids::{FileName, ModId, ProfileName, RelPath, TxnId};
use gtnh_domain::instance::Target;
use gtnh_domain::plan::{
    Approval, ApprovalSource, ConfirmationKind, PlanWarning, PlannedOp, UpdatePlan,
};
use gtnh_domain::result::{HistoryEntry, UpdateOutcome, UpdateResult};
use gtnh_domain::time::Timestamp;
use gtnh_domain::version::{GtnhVersion, InstalledVersion, NightlyTag, ReleaseEntry, ReleaseLabel};
use std::collections::BTreeSet;

fn rel(s: &str) -> RelPath {
    RelPath::parse(s).unwrap()
}

fn release(v: &str) -> InstalledVersion {
    InstalledVersion::Release(
        ReleaseEntry::new(GtnhVersion::parse(v).unwrap(), ReleaseLabel::Stable).unwrap(),
    )
}

fn scope(paths: &[&str]) -> BTreeSet<RelPath> {
    paths.iter().map(|p| rel(p)).collect()
}

fn plan(
    ops: Vec<PlannedOp>,
    snapshot: &[&str],
    warnings: Vec<PlanWarning>,
) -> Result<UpdatePlan, DomainError> {
    UpdatePlan::new(
        Target::Server,
        Some(release("2.9.1")),
        release("2.9.2"),
        ops,
        scope(snapshot),
        warnings,
        false,
    )
}

#[test]
fn destructive_ops_must_be_covered_by_the_snapshot_scope() {
    let ok = plan(
        vec![
            PlannedOp::Replace(rel("mods")),
            PlannedOp::Remove(rel("config/old.cfg")),
            PlannedOp::Add(rel("newdir")),
        ],
        &["mods", "config"],
        vec![],
    );
    assert!(ok.is_ok());
    let uncovered = plan(vec![PlannedOp::Replace(rel("scripts"))], &["mods"], vec![]);
    assert!(matches!(uncovered, Err(DomainError::UnprotectedOp { .. })));
    let prefix_is_not_ancestor = plan(vec![PlannedOp::Remove(rel("modsextra"))], &["mods"], vec![]);
    assert!(matches!(
        prefix_is_not_ancestor,
        Err(DomainError::UnprotectedOp { .. })
    ));
}

#[test]
fn snapshot_coverage_is_case_insensitive() {
    assert!(
        plan(
            vec![PlannedOp::Replace(rel("Config/NEI"))],
            &["config"],
            vec![]
        )
        .is_ok()
    );
}

#[test]
fn reserved_tool_dir_is_never_in_ops_or_scope() {
    let in_op = plan(vec![PlannedOp::Add(rel(".gtnh-updater/x"))], &[], vec![]);
    assert!(matches!(in_op, Err(DomainError::ReservedPath { .. })));
    let in_scope = plan(
        vec![PlannedOp::Replace(rel("mods"))],
        &["mods", ".GTNH-UPDATER"],
        vec![],
    );
    assert!(matches!(in_scope, Err(DomainError::ReservedPath { .. })));
}

#[test]
fn same_version_requires_force_clean_sync() {
    let same = UpdatePlan::new(
        Target::Server,
        Some(release("2.9.2")),
        release("2.9.2"),
        vec![PlannedOp::Replace(rel("mods"))],
        scope(&["mods"]),
        vec![],
        false,
    );
    assert!(matches!(
        same,
        Err(DomainError::InvalidPlan {
            reason: PlanReason::AlreadyInstalled
        })
    ));
    let forced = UpdatePlan::new(
        Target::Server,
        Some(release("2.9.2")),
        release("2.9.2"),
        vec![PlannedOp::Replace(rel("mods"))],
        scope(&["mods"]),
        vec![],
        true,
    );
    assert!(forced.is_ok());
    let empty = plan(vec![], &[], vec![]);
    assert!(matches!(
        empty,
        Err(DomainError::InvalidPlan {
            reason: PlanReason::NoOperations
        })
    ));
}

fn unverified_maven() -> PlanWarning {
    PlanWarning::UnverifiedMavenArtifacts {
        mods: vec![ModId::parse("X").unwrap()],
    }
}

fn foreign_snapshot() -> PlanWarning {
    PlanWarning::PreviousSnapshotHasForeignFiles {
        files: vec![rel("world/level.dat")],
    }
}

fn approval(source: ApprovalSource, acks: &[ConfirmationKind]) -> Approval {
    Approval::new(source, acks.iter().copied().collect())
}

#[test]
fn warnings_declare_their_confirmation() {
    assert_eq!(
        unverified_maven().confirmation(),
        Some(ConfirmationKind::UnverifiedArtifacts)
    );
    assert_eq!(
        foreign_snapshot().confirmation(),
        Some(ConfirmationKind::PurgeForeignSnapshot)
    );
    let pack = PlanWarning::UnverifiedPack {
        artifact: FileName::parse("pack.zip").unwrap(),
    };
    assert_eq!(pack.confirmation(), None, "D4: solo avviso");
    assert_eq!(PlanWarning::Downgrade.confirmation(), None);
}

#[test]
fn unverified_maven_artifacts_need_explicit_acknowledgement() {
    let p = plan(
        vec![PlannedOp::Replace(rel("mods"))],
        &["mods"],
        vec![unverified_maven()],
    )
    .unwrap();
    let missing = p
        .clone()
        .approve(approval(ApprovalSource::Interactive, &[]));
    assert!(matches!(
        missing,
        Err(DomainError::PlanNotApprovable { .. })
    ));
    let ok = p
        .approve(approval(
            ApprovalSource::Interactive,
            &[ConfirmationKind::UnverifiedArtifacts],
        ))
        .unwrap();
    assert!(
        ok.purge_previous_snapshot(),
        "nessun file estraneo: purge normale (R3)"
    );
}

#[test]
fn interactive_purge_confirmation_is_optional_and_keeps_snapshot_when_absent() {
    let p = plan(
        vec![PlannedOp::Replace(rel("mods"))],
        &["mods"],
        vec![foreign_snapshot()],
    )
    .unwrap();
    let kept = p
        .clone()
        .approve(approval(ApprovalSource::Interactive, &[]))
        .unwrap();
    assert!(
        !kept.purge_previous_snapshot(),
        "U5: senza conferma lo snapshot resta"
    );
    let purged = p
        .approve(approval(
            ApprovalSource::Interactive,
            &[ConfirmationKind::PurgeForeignSnapshot],
        ))
        .unwrap();
    assert!(purged.purge_previous_snapshot());
}

#[test]
fn headless_approval_needs_a_flag_for_every_confirmation() {
    let p = plan(
        vec![PlannedOp::Replace(rel("mods"))],
        &["mods"],
        vec![foreign_snapshot(), unverified_maven()],
    )
    .unwrap();
    let only_one = p.clone().approve(approval(
        ApprovalSource::CliFlags,
        &[ConfirmationKind::UnverifiedArtifacts],
    ));
    assert!(
        matches!(only_one, Err(DomainError::PlanNotApprovable { .. })),
        "U8: annullato senza flag"
    );
    let both = p
        .approve(approval(
            ApprovalSource::CliFlags,
            &[
                ConfirmationKind::UnverifiedArtifacts,
                ConfirmationKind::PurgeForeignSnapshot,
            ],
        ))
        .unwrap();
    assert!(both.purge_previous_snapshot());
    assert_eq!(both.approval().source(), ApprovalSource::CliFlags);
}

#[test]
fn purge_flag_without_foreign_files_has_no_effect() {
    let p = plan(vec![PlannedOp::Replace(rel("mods"))], &["mods"], vec![]).unwrap();
    let a = p
        .approve(approval(
            ApprovalSource::CliFlags,
            &[ConfirmationKind::PurgeForeignSnapshot],
        ))
        .unwrap();
    assert!(
        a.purge_previous_snapshot(),
        "nessun file estraneo: il purge non richiede conferma"
    );
}

#[test]
fn history_entry_records_outcome_and_unverified_flag() {
    let result = UpdateResult::new(
        TxnId::parse("6f1c2a4e-8b0d-4c3e-9a55-0d2f4e6a7b8c").unwrap(),
        UpdateOutcome::Committed,
        Some(release("2.9.1")),
        release("2.9.2"),
        vec![PlanWarning::UnverifiedPack {
            artifact: FileName::parse("pack.zip").unwrap(),
        }],
    );
    assert_eq!(
        result.txn_id(),
        TxnId::parse("6f1c2a4e-8b0d-4c3e-9a55-0d2f4e6a7b8c").unwrap()
    );
    assert_eq!(result.outcome(), UpdateOutcome::Committed);
    assert_eq!(
        result.warnings(),
        [PlanWarning::UnverifiedPack {
            artifact: FileName::parse("pack.zip").unwrap(),
        }]
    );
    let entry = HistoryEntry::from_result(
        Timestamp::from_unix_millis(5),
        ProfileName::parse("server").unwrap(),
        &result,
        "+3 -1".to_owned(),
    );
    assert_eq!(entry.channel(), Channel::Release);
    assert_eq!(entry.outcome(), UpdateOutcome::Committed);
    assert!(entry.unverified());
    let json = serde_json::to_string(&entry).unwrap();
    assert_eq!(serde_json::from_str::<HistoryEntry>(&json).unwrap(), entry);
}

#[test]
fn downgrade_warning_is_added_automatically() {
    let p = UpdatePlan::new(
        Target::Server,
        Some(release("2.9.2")),
        release("2.9.1"),
        vec![PlannedOp::Replace(rel("mods"))],
        scope(&["mods"]),
        vec![],
        false,
    )
    .unwrap();
    assert_eq!(p.warnings(), &[PlanWarning::Downgrade]);
    let up = plan(vec![PlannedOp::Replace(rel("mods"))], &["mods"], vec![]).unwrap();
    assert!(up.warnings().is_empty());
}

fn nightly(channel: NightlyChannel, tag: &str) -> InstalledVersion {
    InstalledVersion::Nightly {
        channel,
        tag: NightlyTag::parse(tag).unwrap(),
    }
}

fn plan_between(from: Option<InstalledVersion>, to: InstalledVersion) -> UpdatePlan {
    UpdatePlan::new(
        Target::Client,
        from,
        to,
        vec![PlannedOp::Replace(rel("mods"))],
        scope(&["mods"]),
        vec![],
        false,
    )
    .unwrap()
}

const OLDER_TAG: &str = "2.9.0-nightly-2026-05-10";
const NEWER_TAG: &str = "2.9.0-nightly-2026-05-11";

#[test]
fn release_to_nightly_is_a_channel_switch_not_a_downgrade() {
    let p = plan_between(
        Some(release("2.9.1")),
        nightly(NightlyChannel::Daily, NEWER_TAG),
    );
    assert_eq!(
        p.warnings(),
        &[PlanWarning::ChannelSwitch {
            from: Channel::Release,
            to: Channel::Daily,
        }]
    );
}

#[test]
fn nightly_to_release_is_a_channel_switch_not_a_downgrade() {
    let p = plan_between(
        Some(nightly(NightlyChannel::Experimental, NEWER_TAG)),
        release("2.9.1"),
    );
    assert_eq!(
        p.warnings(),
        &[PlanWarning::ChannelSwitch {
            from: Channel::Experimental,
            to: Channel::Release,
        }]
    );
}

#[test]
fn switching_between_nightly_channels_is_not_a_channel_switch() {
    let p = plan_between(
        Some(nightly(NightlyChannel::Daily, NEWER_TAG)),
        nightly(NightlyChannel::Experimental, NEWER_TAG),
    );
    assert!(p.warnings().is_empty());
}

#[test]
fn nightly_to_older_nightly_tag_is_a_downgrade() {
    let p = plan_between(
        Some(nightly(NightlyChannel::Daily, NEWER_TAG)),
        nightly(NightlyChannel::Daily, OLDER_TAG),
    );
    assert_eq!(p.warnings(), &[PlanWarning::Downgrade]);
}

#[test]
fn nightly_to_newer_nightly_tag_has_no_warning() {
    let p = plan_between(
        Some(nightly(NightlyChannel::Daily, OLDER_TAG)),
        nightly(NightlyChannel::Daily, NEWER_TAG),
    );
    assert!(p.warnings().is_empty());
}

#[test]
fn older_nightly_tag_on_another_nightly_channel_is_only_a_downgrade() {
    let p = plan_between(
        Some(nightly(NightlyChannel::Daily, NEWER_TAG)),
        nightly(NightlyChannel::Experimental, OLDER_TAG),
    );
    assert_eq!(p.warnings(), &[PlanWarning::Downgrade]);
}

#[test]
fn release_to_experimental_is_a_channel_switch() {
    let p = plan_between(
        Some(release("2.9.1")),
        nightly(NightlyChannel::Experimental, NEWER_TAG),
    );
    assert_eq!(
        p.warnings(),
        &[PlanWarning::ChannelSwitch {
            from: Channel::Release,
            to: Channel::Experimental,
        }]
    );
}

#[test]
fn first_install_has_no_version_warnings() {
    let p = plan_between(None, nightly(NightlyChannel::Daily, NEWER_TAG));
    assert!(p.warnings().is_empty());
}

#[test]
fn channel_switch_is_not_a_confirmation() {
    let w = PlanWarning::ChannelSwitch {
        from: Channel::Release,
        to: Channel::Daily,
    };
    assert_eq!(w.confirmation(), None);
    assert!(!w.is_unverified());
}

fn history_entry(warnings: Vec<PlanWarning>) -> HistoryEntry {
    let result = UpdateResult::new(
        TxnId::parse("6f1c2a4e-8b0d-4c3e-9a55-0d2f4e6a7b8c").unwrap(),
        UpdateOutcome::Committed,
        Some(release("2.9.1")),
        release("2.9.2"),
        warnings,
    );
    HistoryEntry::from_result(
        Timestamp::from_unix_millis(5),
        ProfileName::parse("server").unwrap(),
        &result,
        "+3 -1".to_owned(),
    )
}

fn unverified_pack() -> PlanWarning {
    PlanWarning::UnverifiedPack {
        artifact: FileName::parse("pack.zip").unwrap(),
    }
}

#[test]
fn history_entry_json_roundtrip_keeps_a_valid_entry() {
    let entry = history_entry(vec![unverified_pack()]);
    let json = serde_json::to_string(&entry).unwrap();
    let back: HistoryEntry = serde_json::from_str(&json).unwrap();
    assert_eq!(back, entry);
    assert_eq!(back.channel(), Channel::Release);
    assert!(back.unverified());
}

#[test]
fn history_entry_json_rejects_a_channel_that_differs_from_the_target_version() {
    let mut json = serde_json::to_value(history_entry(vec![])).unwrap();
    json["channel"] = serde_json::json!("daily");
    let err =
        serde_json::from_value::<HistoryEntry>(json).expect_err("canale incoerente deve fallire");
    assert!(
        err.to_string()
            .contains(&HistoryEntryReason::ChannelMismatch.to_string()),
        "{err}"
    );
}
