#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::DomainError;
use gtnh_domain::channel::Channel;
use gtnh_domain::ids::{FileName, ModId, ProfileName, RelPath, TxnId};
use gtnh_domain::instance::Target;
use gtnh_domain::plan::{
    Approval, ApprovalSource, ConfirmationKind, PlanWarning, PlannedOp, UpdatePlan,
};
use gtnh_domain::result::{HistoryEntry, UpdateOutcome, UpdateResult};
use gtnh_domain::time::Timestamp;
use gtnh_domain::version::{GtnhVersion, InstalledVersion, ReleaseEntry, ReleaseLabel};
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
    assert!(matches!(same, Err(DomainError::InvalidPlan { .. })));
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
    assert!(matches!(empty, Err(DomainError::InvalidPlan { .. })));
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
