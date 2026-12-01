#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::DomainError;
use gtnh_domain::hash::Sha256;
use gtnh_domain::ids::{InstanceId, RelPath, TxnId};
use gtnh_domain::snapshot::{PreviousSnapshot, SnapshotStatus};
use gtnh_domain::time::Timestamp;
use gtnh_domain::txn::{
    Journal, JournalOpKind, Observed, OpStatus, Phase, PreState, RootIdentity, TxnErrorRecord,
    TxnEvent, TxnKind, TxnState, txn_dir,
};

const ALL_STATES: [TxnState; 8] = [
    TxnState::Created,
    TxnState::Preparing,
    TxnState::Prepared,
    TxnState::Applying,
    TxnState::Committed,
    TxnState::RollingBack,
    TxnState::RolledBack,
    TxnState::Failed,
];
const ALL_EVENTS: [TxnEvent; 7] = [
    TxnEvent::BeginPrepare,
    TxnEvent::PrepareDone,
    TxnEvent::BeginApply,
    TxnEvent::Commit,
    TxnEvent::Abort,
    TxnEvent::RollbackDone,
    TxnEvent::RollbackError,
];

/// Tabella attesa (design M2 §6.4, M2-D). Tutto il resto è una transizione invalida.
fn expected(state: TxnState, event: TxnEvent) -> Option<TxnState> {
    use TxnEvent as E;
    use TxnState as S;
    match (state, event) {
        (S::Created, E::BeginPrepare) => Some(S::Preparing),
        (S::Preparing, E::PrepareDone) => Some(S::Prepared),
        (S::Prepared, E::BeginApply) => Some(S::Applying),
        (S::Applying, E::Commit) => Some(S::Committed),
        (S::Created | S::Preparing | S::Prepared, E::Abort) => Some(S::Failed),
        (S::Applying, E::Abort) => Some(S::RollingBack),
        (S::RollingBack, E::RollbackDone) => Some(S::RolledBack),
        (S::RollingBack, E::RollbackError) => Some(S::RollingBack),
        _ => None,
    }
}

#[test]
fn transition_table_is_exhaustive() {
    for state in ALL_STATES {
        for event in ALL_EVENTS {
            match (state.transition(event), expected(state, event)) {
                (Ok(next), Some(want)) => assert_eq!(next, want, "{state:?} + {event:?}"),
                (Err(DomainError::InvalidTransition { from, event: e }), None) => {
                    assert_eq!((from, e), (state, event));
                }
                (got, want) => panic!("{state:?} + {event:?}: ottenuto {got:?}, atteso {want:?}"),
            }
        }
    }
}

#[test]
fn failed_is_reachable_only_before_applying() {
    for state in ALL_STATES {
        let reaches_failed = ALL_EVENTS
            .iter()
            .any(|e| state.transition(*e) == Ok(TxnState::Failed));
        let before_apply = matches!(
            state,
            TxnState::Created | TxnState::Preparing | TxnState::Prepared
        );
        assert_eq!(reaches_failed, before_apply, "{state:?}");
    }
}

#[test]
fn terminal_and_blocking_states() {
    for state in ALL_STATES {
        let terminal = matches!(
            state,
            TxnState::Committed | TxnState::RolledBack | TxnState::Failed
        );
        assert_eq!(state.is_terminal(), terminal, "{state:?}");
        if terminal {
            assert!(
                ALL_EVENTS.iter().all(|e| state.transition(*e).is_err()),
                "{state:?} non ha uscite"
            );
        }
        let blocks = matches!(state, TxnState::Applying | TxnState::RollingBack);
        assert_eq!(state.blocks_operations(), blocks, "{state:?}");
    }
}

// ---------- Journal ----------

const ID: &str = "6f1c2a4e-8b0d-4c3e-9a55-0d2f4e6a7b8c";
const PREV: &str = "11111111-2222-4333-8444-555555555555";

fn rel(s: &str) -> RelPath {
    RelPath::parse(s).unwrap()
}

fn at(n: i64) -> Timestamp {
    Timestamp::from_unix_millis(n)
}

fn own(sub: &str) -> RelPath {
    txn_dir(TxnId::parse(ID).unwrap()).join(&rel(sub))
}

fn journal() -> Journal {
    Journal::new(
        TxnId::parse(ID).unwrap(),
        "0.1.0".to_owned(),
        at(0),
        RootIdentity::new(
            std::env::temp_dir().join("srv"),
            InstanceId::parse(PREV).unwrap(),
        )
        .unwrap(),
        TxnKind::Update,
        Sha256::from_bytes([1; 32]),
        Some(PreviousSnapshot::new(
            TxnId::parse(PREV).unwrap(),
            SnapshotStatus::Retained,
        )),
    )
}

fn existed() -> PreState {
    PreState::new(Observed::Dir, Observed::Absent)
}

fn fresh() -> PreState {
    PreState::new(Observed::Absent, Observed::Absent)
}

fn snapshot_mods(j: Journal) -> (Journal, u64) {
    j.push_op(
        Phase::Snapshot,
        JournalOpKind::Move {
            from: rel("mods"),
            to: own("snapshot/mods"),
        },
        existed(),
    )
    .unwrap()
}

fn apply_mods(j: Journal) -> (Journal, u64) {
    j.push_op(
        Phase::Apply,
        JournalOpKind::Move {
            from: own("staging/mods"),
            to: rel("mods"),
        },
        PreState::new(Observed::Dir, Observed::Dir),
    )
    .unwrap()
}

fn applying() -> Journal {
    journal()
        .transition(TxnEvent::BeginPrepare, at(1))
        .unwrap()
        .transition(TxnEvent::PrepareDone, at(2))
        .unwrap()
        .transition(TxnEvent::BeginApply, at(3))
        .unwrap()
}

#[test]
fn new_journal_starts_created_with_history() {
    let j = journal();
    assert_eq!(j.state(), TxnState::Created);
    assert_eq!(j.state_history().len(), 1);
    assert_eq!(j.txn_dir(), txn_dir(TxnId::parse(ID).unwrap()));
    assert_eq!(j.txn_dir().as_str(), format!(".gtnh-updater/txn/{ID}"));
    assert!(matches!(
        j.clone().transition(TxnEvent::Commit, at(1)),
        Err(DomainError::InvalidTransition { .. })
    ));
}

#[test]
fn ops_get_monotonic_sequence_numbers() {
    let (j, s1) = snapshot_mods(applying());
    let (j, s2) = apply_mods(j);
    assert_eq!((s1, s2), (1, 2));
    assert_eq!(j.ops().len(), 2);
    assert!(j.ops().iter().all(|o| o.status() == OpStatus::Intent));
    assert!(j.ops()[0].is_atomic());
}

#[test]
fn apply_over_existing_content_needs_an_earlier_snapshot() {
    let unprotected = applying().push_op(
        Phase::Apply,
        JournalOpKind::Move {
            from: own("staging/mods"),
            to: rel("mods"),
        },
        PreState::new(Observed::Dir, Observed::Dir),
    );
    assert!(matches!(
        unprotected,
        Err(DomainError::UnprotectedOp { .. })
    ));
    let new_path = applying().push_op(
        Phase::Apply,
        JournalOpKind::Move {
            from: own("staging/extra"),
            to: rel("extra"),
        },
        fresh(),
    );
    assert!(
        new_path.is_ok(),
        "un percorso che non esisteva non richiede snapshot"
    );
    let write = applying().push_op(
        Phase::Apply,
        JournalOpKind::Write {
            path: rel("config/a.cfg"),
            sha256: Sha256::from_bytes([2; 32]),
        },
        PreState::new(Observed::Absent, Observed::File { size: 3 }),
    );
    assert!(matches!(write, Err(DomainError::UnprotectedOp { .. })));
}

#[test]
fn apply_done_requires_its_snapshot_done() {
    let (j, snap) = snapshot_mods(applying());
    let (j, apply) = apply_mods(j);
    assert!(matches!(
        j.clone().mark(apply, OpStatus::Done),
        Err(DomainError::UnprotectedOp { .. })
    ));
    let j = j
        .mark(snap, OpStatus::Done)
        .unwrap()
        .mark(apply, OpStatus::Done)
        .unwrap();
    assert_eq!(j.ops()[1].status(), OpStatus::Done);
}

#[test]
fn snapshot_and_apply_ops_only_while_applying() {
    let created = journal();
    let r = created.push_op(
        Phase::Snapshot,
        JournalOpKind::Move {
            from: rel("mods"),
            to: own("snapshot/mods"),
        },
        existed(),
    );
    assert!(
        matches!(r, Err(DomainError::InvalidJournal { .. })),
        "P-D3: lo snapshot è la prima sotto-fase di Applying"
    );
}

#[test]
fn snapshot_ops_move_instance_content_into_own_snapshot_dir() {
    let wrong_dest = applying().push_op(
        Phase::Snapshot,
        JournalOpKind::Move {
            from: rel("mods"),
            to: rel("mods-old"),
        },
        existed(),
    );
    assert!(matches!(
        wrong_dest,
        Err(DomainError::InvalidJournal { .. })
    ));
    let reserved_src = applying().push_op(
        Phase::Snapshot,
        JournalOpKind::Move {
            from: own("staging/x"),
            to: own("snapshot/x"),
        },
        existed(),
    );
    assert!(matches!(
        reserved_src,
        Err(DomainError::ReservedPath { .. })
    ));
    let other_txn = applying().push_op(
        Phase::Snapshot,
        JournalOpKind::Move {
            from: rel("mods"),
            to: txn_dir(TxnId::parse(PREV).unwrap()).join(&rel("snapshot/mods")),
        },
        existed(),
    );
    assert!(matches!(other_txn, Err(DomainError::InvalidJournal { .. })));
}

#[test]
fn delete_only_after_terminal_states() {
    let (j, _) = snapshot_mods(applying());
    let early = j.clone().push_op(
        Phase::Cleanup,
        JournalOpKind::Delete {
            path: own("staging"),
        },
        PreState::new(Observed::Dir, Observed::Absent),
    );
    assert!(matches!(early, Err(DomainError::InvalidJournal { .. })));
    let early_purge = j.push_op(
        Phase::Purge,
        JournalOpKind::Delete {
            path: txn_dir(TxnId::parse(PREV).unwrap()),
        },
        PreState::new(Observed::Dir, Observed::Absent),
    );
    assert!(
        matches!(early_purge, Err(DomainError::InvalidJournal { .. })),
        "M2-D: cancellazione definitiva solo dopo il commit"
    );
}

fn committed() -> Journal {
    let (j, snap) = snapshot_mods(applying());
    let (j, apply) = apply_mods(j);
    j.mark(snap, OpStatus::Done)
        .unwrap()
        .mark(apply, OpStatus::Done)
        .unwrap()
        .transition(TxnEvent::Commit, at(9))
        .unwrap()
}

#[test]
fn purge_of_previous_snapshot_after_commit() {
    let j = committed()
        .with_previous_snapshot_status(SnapshotStatus::PurgePending)
        .unwrap();
    let prev_dir = txn_dir(TxnId::parse(PREV).unwrap());
    let (j, seq) = j
        .push_op(
            Phase::Purge,
            JournalOpKind::Delete {
                path: prev_dir.join(&rel("snapshot")),
            },
            PreState::new(Observed::Dir, Observed::Absent),
        )
        .unwrap();
    let j = j.mark(seq, OpStatus::Done).unwrap();
    assert_eq!(j.ops().last().unwrap().status(), OpStatus::Done);
    let not_prev = j.clone().push_op(
        Phase::Purge,
        JournalOpKind::Delete { path: rel("mods") },
        PreState::new(Observed::Dir, Observed::Absent),
    );
    assert!(
        matches!(not_prev, Err(DomainError::InvalidJournal { .. })),
        "mai cancellare contenuto dell'istanza"
    );
    let own_snapshot = j.push_op(
        Phase::Purge,
        JournalOpKind::Delete {
            path: own("snapshot"),
        },
        PreState::new(Observed::Dir, Observed::Absent),
    );
    assert!(
        matches!(own_snapshot, Err(DomainError::InvalidJournal { .. })),
        "lo snapshot appena creato resta per il rollback"
    );
}

#[test]
fn purge_requires_previous_snapshot_marked_pending() {
    let prev_dir = txn_dir(TxnId::parse(PREV).unwrap());
    let r = committed().push_op(
        Phase::Purge,
        JournalOpKind::Delete { path: prev_dir },
        PreState::new(Observed::Dir, Observed::Absent),
    );
    assert!(
        matches!(r, Err(DomainError::InvalidJournal { .. })),
        "Retained (U5): niente purge"
    );
}

#[test]
fn cleanup_of_staging_and_tmp_allowed_in_any_terminal_state() {
    let failed = journal().transition(TxnEvent::Abort, at(1)).unwrap();
    for sub in ["staging", "tmp/x.tmp"] {
        assert!(
            failed
                .clone()
                .push_op(
                    Phase::Cleanup,
                    JournalOpKind::Delete { path: own(sub) },
                    PreState::new(Observed::Dir, Observed::Absent)
                )
                .is_ok(),
            "P-D1: {sub}"
        );
    }
    let snapshot = failed.push_op(
        Phase::Cleanup,
        JournalOpKind::Delete {
            path: own("snapshot"),
        },
        PreState::new(Observed::Dir, Observed::Absent),
    );
    assert!(matches!(snapshot, Err(DomainError::InvalidJournal { .. })));
}

#[test]
fn failed_journal_cannot_contain_instance_ops() {
    let (j, _) = snapshot_mods(applying());
    let tampered = serde_json::to_string(&j)
        .unwrap()
        .replace("\"applying\"", "\"failed\"");
    assert!(serde_json::from_str::<Journal>(&tampered).is_err());
}

#[test]
fn rollback_marks_ops_undone_and_errors_are_append_only() {
    let (j, snap) = snapshot_mods(applying());
    let j = j
        .mark(snap, OpStatus::Done)
        .unwrap()
        .transition(TxnEvent::Abort, at(4))
        .unwrap();
    assert_eq!(j.state(), TxnState::RollingBack);
    let err = TxnErrorRecord::new(
        at(5),
        TxnState::RollingBack,
        Some(Phase::Snapshot),
        Some(snap),
        "conflict".to_owned(),
        "entrambi presenti".to_owned(),
        None,
    )
    .unwrap();
    let j = j
        .record_error(err.clone())
        .transition(TxnEvent::RollbackError, at(5))
        .unwrap();
    assert_eq!(
        j.state(),
        TxnState::RollingBack,
        "M2-D: errore nel rollback → resta RollingBack"
    );
    assert_eq!(j.errors(), &[err]);
    let j = j
        .mark(snap, OpStatus::Undone)
        .unwrap()
        .transition(TxnEvent::RollbackDone, at(6))
        .unwrap();
    assert_eq!(j.state(), TxnState::RolledBack);
    assert!(
        matches!(
            j.clone().mark(snap, OpStatus::Done),
            Err(DomainError::InvalidJournal { .. })
        ),
        "Undone è definitivo"
    );
    assert!(matches!(
        j.mark(99, OpStatus::Done),
        Err(DomainError::InvalidJournal { .. })
    ));
}

#[test]
fn rollback_done_requires_every_instance_op_undone() {
    let (j, snap) = snapshot_mods(applying());
    let j = j
        .mark(snap, OpStatus::Done)
        .unwrap()
        .transition(TxnEvent::Abort, at(4))
        .unwrap();
    assert!(matches!(
        j.transition(TxnEvent::RollbackDone, at(5)),
        Err(DomainError::InvalidJournal { .. })
    ));
}

#[test]
fn commit_requires_every_op_done() {
    let (j, _) = snapshot_mods(applying());
    assert!(matches!(
        j.transition(TxnEvent::Commit, at(5)),
        Err(DomainError::InvalidJournal { .. })
    ));
}

#[test]
fn copy_then_delete_is_marked_non_atomic() {
    let (j, _) = applying()
        .push_op(
            Phase::Snapshot,
            JournalOpKind::CopyThenDelete {
                from: rel("mods"),
                to: own("snapshot/mods"),
                manifest: None,
            },
            existed(),
        )
        .unwrap();
    assert!(!j.ops()[0].is_atomic());
}

#[test]
fn baseline_lives_in_own_txn_dir() {
    let j = journal().with_baseline(own("baseline/config.zip")).unwrap();
    assert_eq!(j.baseline(), Some(&own("baseline/config.zip")));
    assert!(matches!(
        journal().with_baseline(rel("config.zip")),
        Err(DomainError::InvalidJournal { .. })
    ));
}

#[test]
fn error_record_requires_a_kind() {
    assert!(
        TxnErrorRecord::new(
            at(0),
            TxnState::Applying,
            None,
            None,
            String::new(),
            "x".to_owned(),
            None
        )
        .is_err()
    );
}

#[test]
fn journal_serde_roundtrip_revalidates() {
    let j = committed();
    let json = serde_json::to_string_pretty(&j).unwrap();
    assert!(json.contains("\"schema_version\": 1"));
    assert_eq!(serde_json::from_str::<Journal>(&json).unwrap(), j);
    let bad_schema = json.replace("\"schema_version\": 1", "\"schema_version\": 2");
    assert!(serde_json::from_str::<Journal>(&bad_schema).is_err());
    let unordered = json.replacen("\"seq\": 1", "\"seq\": 7", 1);
    assert!(serde_json::from_str::<Journal>(&unordered).is_err());
}

mod props {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        /// Qualunque sequenza di eventi applicata alla macchina a stati resta nella tabella.
        #[test]
        fn random_event_sequences_follow_the_table(events in prop::collection::vec(0usize..7, 0..20)) {
            let mut state = TxnState::Created;
            for i in events {
                let event = ALL_EVENTS[i];
                match state.transition(event) {
                    Ok(next) => { prop_assert_eq!(Some(next), expected(state, event)); state = next; }
                    Err(_) => prop_assert_eq!(expected(state, event), None),
                }
            }
        }

        #[test]
        fn journal_with_many_snapshot_ops_roundtrips(names in prop::collection::btree_set("[a-z]{1,8}", 1..8)) {
            let mut j = applying();
            for n in &names {
                let (next, seq) = j.push_op(Phase::Snapshot, JournalOpKind::Move { from: rel(n), to: own(&format!("snapshot/{n}")) }, existed()).unwrap();
                j = next.mark(seq, OpStatus::Done).unwrap();
            }
            let back: Journal = serde_json::from_str(&serde_json::to_string(&j).unwrap()).unwrap();
            prop_assert_eq!(back, j);
        }
    }
}
