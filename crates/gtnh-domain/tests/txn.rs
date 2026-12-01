#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::DomainError;
use gtnh_domain::error::JournalReason;
use gtnh_domain::hash::Sha256;
use gtnh_domain::ids::{InstanceId, RelPath, TxnId};
use gtnh_domain::snapshot::{PreviousSnapshot, SnapshotStatus};
use gtnh_domain::time::Timestamp;
use gtnh_domain::txn::{
    Journal, JournalOpKind, ManifestEntry, Observed, OpStatus, Phase, PreState, RootIdentity,
    TxnErrorRecord, TxnEvent, TxnKind, TxnState, txn_dir,
};
use serde_json::{Value, json};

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

fn new_journal(previous: Option<PreviousSnapshot>) -> Result<Journal, DomainError> {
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
        previous,
    )
}

fn journal() -> Journal {
    new_journal(Some(PreviousSnapshot::new(
        TxnId::parse(PREV).unwrap(),
        SnapshotStatus::Retained,
    )))
    .unwrap()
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

fn error_record(state: TxnState, op_seq: Option<u64>) -> TxnErrorRecord {
    TxnErrorRecord::new(
        at(4),
        state,
        Some(Phase::Apply),
        op_seq,
        "io".to_owned(),
        "errore di prova".to_owned(),
        Some(5),
    )
    .unwrap()
}

/// Rappresentazione JSON del journal, da manomettere nei test di lettura.
fn value_of(j: &Journal) -> Value {
    serde_json::to_value(j).unwrap()
}

/// Lettura di un JSON: deve fallire, e restituisce il messaggio dell'errore.
/// Serde incapsula il `DomainError` in un messaggio, quindi le varianti si riconoscono
/// dal testo di `Display`.
fn read_error(value: &Value) -> String {
    serde_json::from_value::<Journal>(value.clone())
        .unwrap_err()
        .to_string()
}

fn journal_error(value: &Value) -> String {
    let message = read_error(value);
    assert!(
        message.contains("journal non valido: "),
        "errore inatteso: {message}"
    );
    message
}

#[test]
fn new_journal_starts_created_with_history() {
    let j = journal();
    assert_eq!(j.state(), TxnState::Created);
    assert_eq!(j.state_history().len(), 1);
    assert_eq!(j.state_history()[0].state(), TxnState::Created);
    assert_eq!(j.state_history()[0].at(), at(0));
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
fn snapshot_only_in_intent_does_not_protect_the_path() {
    let (j, _) = snapshot_mods(applying());
    let (j, apply) = apply_mods(j);
    let r = j.mark(apply, OpStatus::Done);
    assert!(
        matches!(r, Err(DomainError::UnprotectedOp { .. })),
        "uno snapshot solo in Intent non protegge il percorso"
    );
}

#[test]
fn covered_if_any_done_snapshot_covers_the_path() {
    // Il primo snapshot che copre `mods` resta in Intent; un secondo, completato, lo copre.
    let (j, _) = snapshot_mods(applying());
    let (j, second) = snapshot_mods(j);
    let (j, apply) = apply_mods(j);
    let j = j
        .mark(second, OpStatus::Done)
        .unwrap()
        .mark(apply, OpStatus::Done)
        .unwrap();
    assert_eq!(j.ops()[2].status(), OpStatus::Done);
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
        matches!(
            r,
            Err(DomainError::InvalidJournal {
                reason: JournalReason::PhaseNotAllowedInState,
                ..
            })
        ),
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
        Err(DomainError::InvalidJournal {
            reason: JournalReason::SnapshotNotInOwnDir,
            ..
        })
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
    assert!(matches!(
        other_txn,
        Err(DomainError::InvalidJournal {
            reason: JournalReason::SnapshotNotInOwnDir,
            ..
        })
    ));
}

#[test]
fn apply_cannot_target_tool_dir() {
    let r = applying().push_op(
        Phase::Apply,
        JournalOpKind::Move {
            from: own("staging/x"),
            to: rel(".gtnh-updater/x"),
        },
        fresh(),
    );
    assert!(matches!(r, Err(DomainError::ReservedPath { .. })));
}

#[test]
fn snapshot_of_mods_does_not_protect_sibling_with_common_prefix() {
    let (j, _) = snapshot_mods(applying());
    let sibling = j.clone().push_op(
        Phase::Apply,
        JournalOpKind::Move {
            from: own("staging/mods-old"),
            to: rel("mods-old"),
        },
        PreState::new(Observed::Dir, Observed::Dir),
    );
    assert!(matches!(sibling, Err(DomainError::UnprotectedOp { .. })));
    let inside = j.push_op(
        Phase::Apply,
        JournalOpKind::Move {
            from: own("staging/x"),
            to: rel("mods/x"),
        },
        PreState::new(Observed::Dir, Observed::Dir),
    );
    assert!(inside.is_ok(), "mods/x sta sotto lo snapshot di mods");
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
    assert!(matches!(
        early,
        Err(DomainError::InvalidJournal {
            reason: JournalReason::PhaseNotAllowedInState,
            ..
        })
    ));
    let early_purge = j.push_op(
        Phase::Purge,
        JournalOpKind::Delete {
            path: txn_dir(TxnId::parse(PREV).unwrap()),
        },
        PreState::new(Observed::Dir, Observed::Absent),
    );
    assert!(
        matches!(
            early_purge,
            Err(DomainError::InvalidJournal {
                reason: JournalReason::PhaseNotAllowedInState,
                ..
            })
        ),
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
        matches!(
            not_prev,
            Err(DomainError::InvalidJournal {
                reason: JournalReason::PurgeOutsidePreviousSnapshot,
                ..
            })
        ),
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
        matches!(
            own_snapshot,
            Err(DomainError::InvalidJournal {
                reason: JournalReason::PurgeOutsidePreviousSnapshot,
                ..
            })
        ),
        "lo snapshot appena creato resta per il rollback"
    );
}

#[test]
fn purged_journal_roundtrips() {
    let (j, seq) = committed()
        .with_previous_snapshot_status(SnapshotStatus::PurgePending)
        .unwrap()
        .push_op(
            Phase::Purge,
            JournalOpKind::Delete {
                path: txn_dir(TxnId::parse(PREV).unwrap()).join(&rel("snapshot")),
            },
            existed(),
        )
        .unwrap();
    let j = j
        .mark(seq, OpStatus::Done)
        .unwrap()
        .with_previous_snapshot_status(SnapshotStatus::Purged)
        .unwrap();
    let back: Journal = serde_json::from_value(value_of(&j)).unwrap();
    assert_eq!(back, j, "un purge completato deve potersi rileggere");
}

#[test]
fn read_rejects_purge_when_previous_snapshot_is_retained() {
    let (j, seq) = committed()
        .with_previous_snapshot_status(SnapshotStatus::PurgePending)
        .unwrap()
        .push_op(
            Phase::Purge,
            JournalOpKind::Delete {
                path: txn_dir(TxnId::parse(PREV).unwrap()).join(&rel("snapshot")),
            },
            existed(),
        )
        .unwrap();
    let j = j.mark(seq, OpStatus::Done).unwrap();
    let mut value = value_of(&j);
    value["previous_snapshot"]["status"] = json!("retained");
    let message = journal_error(&value);
    assert!(
        message.contains("purge senza conferma"),
        "U5: senza conferma lo snapshot resta: {message}"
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
        matches!(
            r,
            Err(DomainError::InvalidJournal {
                reason: JournalReason::PhaseNotAllowedInState,
                ..
            })
        ),
        "Retained (U5): niente purge"
    );
}

#[test]
fn journal_cannot_purge_its_own_snapshot() {
    let own_previous = new_journal(Some(PreviousSnapshot::new(
        TxnId::parse(ID).unwrap(),
        SnapshotStatus::Retained,
    )));
    assert!(matches!(
        own_previous,
        Err(DomainError::InvalidJournal {
            reason: JournalReason::PreviousSnapshotSameTxn,
            ..
        })
    ));
}

#[test]
fn read_rejects_own_transaction_as_previous_snapshot() {
    let mut value = value_of(&journal());
    value["previous_snapshot"]["txn_id"] = json!(ID);
    let message = journal_error(&value);
    assert!(message.contains("snapshot precedente della stessa transazione"));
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
    assert!(matches!(
        snapshot,
        Err(DomainError::InvalidJournal {
            reason: JournalReason::CleanupOutsideOwnDirs,
            ..
        })
    ));
}

#[test]
fn failed_journal_cannot_contain_instance_ops() {
    let (j, _) = snapshot_mods(applying());
    let value = value_of(&j);
    let tampered = value.to_string().replace("\"applying\"", "\"failed\"");
    assert!(tampered.contains("\"failed\""));
    let message = journal_error(&serde_json::from_str(&tampered).unwrap());
    assert!(message.contains("operazione sull'istanza incoerente con lo stato"));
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
        .unwrap()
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
            Err(DomainError::InvalidJournal {
                reason: JournalReason::OpStatusChangeNotAllowed,
                ..
            })
        ),
        "Undone è definitivo"
    );
    assert!(matches!(
        j.mark(99, OpStatus::Done),
        Err(DomainError::InvalidJournal {
            reason: JournalReason::OpNotFound,
            ..
        })
    ));
}

#[test]
fn rolling_back_journal_roundtrips_through_rollback_error() {
    let (j, snap) = snapshot_mods(applying());
    let j = j
        .mark(snap, OpStatus::Done)
        .unwrap()
        .transition(TxnEvent::Abort, at(4))
        .unwrap()
        .transition(TxnEvent::RollbackError, at(5))
        .unwrap();
    let back: Journal = serde_json::from_value(value_of(&j)).unwrap();
    assert_eq!(back, j, "RollingBack→RollingBack è un passaggio ammesso");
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
        Err(DomainError::InvalidJournal {
            reason: JournalReason::RollbackWithUnundoneOps,
            ..
        })
    ));
}

#[test]
fn commit_requires_every_op_done() {
    let (j, _) = snapshot_mods(applying());
    assert!(matches!(
        j.transition(TxnEvent::Commit, at(5)),
        Err(DomainError::InvalidJournal {
            reason: JournalReason::CommitWithPendingOps,
            ..
        })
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
fn manifest_entry_exposes_its_fields() {
    let entry = ManifestEntry::new(rel("mods/a.jar"), 10, Sha256::from_bytes([3; 32]));
    assert_eq!(entry.path(), &rel("mods/a.jar"));
    assert_eq!(entry.size(), 10);
    assert_eq!(entry.sha256(), Sha256::from_bytes([3; 32]));
}

#[test]
fn baseline_lives_in_own_txn_dir() {
    let j = journal().with_baseline(own("baseline/config.zip")).unwrap();
    assert_eq!(j.baseline(), Some(&own("baseline/config.zip")));
    assert!(matches!(
        journal().with_baseline(rel("config.zip")),
        Err(DomainError::InvalidJournal {
            reason: JournalReason::BaselineNotOwn,
            ..
        })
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
fn error_record_rejects_blank_kind_when_deserialized() {
    let record = error_record(TxnState::Applying, None);
    for blank in ["", "   "] {
        let mut value = serde_json::to_value(&record).unwrap();
        value["kind"] = json!(blank);
        assert!(
            serde_json::from_value::<TxnErrorRecord>(value).is_err(),
            "kind {blank:?}"
        );
    }
}

#[test]
fn error_record_getters_expose_at_and_os_code() {
    let record = error_record(TxnState::Applying, Some(1));
    assert_eq!(record.at(), at(4));
    assert_eq!(record.os_code(), Some(5));
    assert_eq!(record.op_seq(), Some(1));
}

#[test]
fn record_error_rejects_unknown_op_seq() {
    let (j, _) = snapshot_mods(applying());
    let r = j.record_error(error_record(TxnState::Applying, Some(99)));
    assert!(matches!(
        r,
        Err(DomainError::InvalidJournal {
            reason: JournalReason::ErrorOnMissingOp,
            ..
        })
    ));
}

#[test]
fn record_error_rejects_state_never_reached() {
    let r = journal().record_error(error_record(TxnState::Committed, None));
    assert!(matches!(
        r,
        Err(DomainError::InvalidJournal {
            reason: JournalReason::ErrorStateNotTraversed,
            ..
        })
    ));
}

#[test]
fn read_rejects_error_referencing_unknown_op() {
    let (j, _) = snapshot_mods(applying());
    let j = j
        .record_error(error_record(TxnState::Applying, Some(1)))
        .unwrap();
    let mut value = value_of(&j);
    value["errors"][0]["op_seq"] = json!(99);
    let message = journal_error(&value);
    assert!(message.contains("errore su operazione inesistente"));
}

#[test]
fn read_rejects_error_in_state_never_reached() {
    let j = journal()
        .record_error(error_record(TxnState::Created, None))
        .unwrap();
    let mut value = value_of(&j);
    value["errors"][0]["state"] = json!("committed");
    let message = journal_error(&value);
    assert!(message.contains("errore in uno stato mai attraversato"));
}

#[test]
fn forged_history_skipping_states_is_rejected() {
    let mut value = value_of(&journal());
    value["state"] = json!("committed");
    value["state_history"] = json!([
        {"state": "created", "at": 0},
        {"state": "committed", "at": 1}
    ]);
    let message = journal_error(&value);
    assert!(message.contains("passaggio di stato non ammesso"));
}

#[test]
fn forged_history_applying_directly_from_created_is_rejected() {
    let mut value = value_of(&journal());
    value["state"] = json!("applying");
    value["state_history"] = json!([
        {"state": "created", "at": 0},
        {"state": "applying", "at": 1}
    ]);
    let message = journal_error(&value);
    assert!(message.contains("passaggio di stato non ammesso"));
}

#[test]
fn forged_history_rolled_back_directly_from_created_is_rejected() {
    let mut value = value_of(&journal());
    value["state"] = json!("rolled_back");
    value["state_history"] = json!([
        {"state": "created", "at": 0},
        {"state": "rolled_back", "at": 1}
    ]);
    let message = journal_error(&value);
    assert!(message.contains("passaggio di stato non ammesso"));
}

#[test]
fn history_timestamps_must_not_decrease() {
    let j = journal().transition(TxnEvent::BeginPrepare, at(5)).unwrap();
    let backwards = j.transition(TxnEvent::PrepareDone, at(3));
    assert!(
        matches!(backwards, Err(DomainError::InvalidJournal { .. })),
        "il transition non accetta istanti decrescenti"
    );
    let mut value = value_of(&applying());
    value["state_history"][2]["at"] = json!(0);
    let message = journal_error(&value);
    assert!(message.contains("timestamp decrescente"), "{message}");
}

#[test]
fn history_timestamps_must_not_precede_creation() {
    let mut value = value_of(&applying());
    value["created_at"] = json!(10);
    let message = journal_error(&value);
    assert!(
        message.contains("timestamp anteriore alla creazione"),
        "{message}"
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

#[test]
fn read_rejects_delete_before_commit() {
    let (j, _) = snapshot_mods(applying());
    let mut value = value_of(&j);
    value["ops"].as_array_mut().unwrap().push(json!({
        "seq": 2,
        "phase": "cleanup",
        "op": {"delete": {"path": own("staging")}},
        "status": "intent",
        "pre": {"from": "dir", "to": "absent"}
    }));
    let message = journal_error(&value);
    assert!(message.contains("cancellazione definitiva fuori da uno stato terminale"));
}

#[test]
fn read_rejects_apply_when_snapshot_not_done() {
    let (j, _) = snapshot_mods(applying());
    let (j, _) = apply_mods(j);
    let mut value = value_of(&j);
    value["ops"][1]["status"] = json!("done");
    let message = read_error(&value);
    assert!(message.contains("non protetta dallo snapshot"), "{message}");
}

mod props {
    use super::*;
    use proptest::prelude::*;

    /// Nomi validi per `RelPath`: esclude i nomi riservati di Windows (`nul`, `con`, …).
    fn safe_name() -> impl Strategy<Value = String> {
        "[a-z]{1,8}".prop_filter("nome riservato o non valido", |s| RelPath::parse(s).is_ok())
    }

    fn move_or_copy(from: RelPath, to: RelPath, copy: bool) -> JournalOpKind {
        if copy {
            JournalOpKind::CopyThenDelete {
                from,
                to,
                manifest: None,
            }
        } else {
            JournalOpKind::Move { from, to }
        }
    }

    /// Snapshot di ogni nome, poi apply (Move o Write) di ciascuno, tutto completato.
    fn snapshot_then_apply(names: &[String], copied: &[bool]) -> Journal {
        let pairs = names.iter().zip(copied);
        let snapshotted = pairs.clone().fold(applying(), |j, (name, copy)| {
            let op = move_or_copy(rel(name), own(&format!("snapshot/{name}")), *copy);
            let (next, seq) = j.push_op(Phase::Snapshot, op, existed()).unwrap();
            next.mark(seq, OpStatus::Done).unwrap()
        });
        pairs.fold(snapshotted, |j, (name, copy)| {
            let op = move_or_copy(own(&format!("staging/{name}")), rel(name), *copy);
            let (next, seq) = j
                .push_op(
                    Phase::Apply,
                    op,
                    PreState::new(Observed::Dir, Observed::Dir),
                )
                .unwrap();
            let next = next.mark(seq, OpStatus::Done).unwrap();
            let write = JournalOpKind::Write {
                path: rel(&format!("{name}.cfg")),
                sha256: Sha256::from_bytes([2; 32]),
            };
            let (next, seq) = next.push_op(Phase::Apply, write, fresh()).unwrap();
            next.mark(seq, OpStatus::Done).unwrap()
        })
    }

    fn committed_with_cleanup(names: &[String], copied: &[bool]) -> Journal {
        let j = snapshot_then_apply(names, copied)
            .with_baseline(own("baseline/config.zip"))
            .unwrap()
            .record_error(error_record(TxnState::Applying, None))
            .unwrap()
            .transition(TxnEvent::Commit, at(10))
            .unwrap();
        let (j, seq) = j
            .push_op(
                Phase::Cleanup,
                JournalOpKind::Delete {
                    path: own("staging"),
                },
                existed(),
            )
            .unwrap();
        j.mark(seq, OpStatus::Done).unwrap()
    }

    fn failed_with_cleanup() -> Journal {
        let j = journal()
            .transition(TxnEvent::BeginPrepare, at(1))
            .unwrap()
            .transition(TxnEvent::Abort, at(2))
            .unwrap()
            .record_error(error_record(TxnState::Preparing, None))
            .unwrap()
            .with_baseline(own("baseline/config.zip"))
            .unwrap();
        let (j, first) = j
            .push_op(
                Phase::Cleanup,
                JournalOpKind::Delete {
                    path: own("staging"),
                },
                existed(),
            )
            .unwrap();
        let j = j.mark(first, OpStatus::Done).unwrap();
        let (j, second) = j
            .push_op(
                Phase::Cleanup,
                JournalOpKind::Delete {
                    path: own("tmp/x.tmp"),
                },
                existed(),
            )
            .unwrap();
        j.mark(second, OpStatus::Done).unwrap()
    }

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
        fn journal_with_many_snapshot_ops_roundtrips(names in prop::collection::btree_set(safe_name(), 1..8)) {
            let mut j = applying();
            for n in &names {
                let (next, seq) = j.push_op(Phase::Snapshot, JournalOpKind::Move { from: rel(n), to: own(&format!("snapshot/{n}")) }, existed()).unwrap();
                j = next.mark(seq, OpStatus::Done).unwrap();
            }
            let back: Journal = serde_json::from_str(&serde_json::to_string(&j).unwrap()).unwrap();
            prop_assert_eq!(back, j);
        }

        /// Sequenze valide complete (snapshot, apply, baseline, errori, cleanup) restano rileggibili.
        #[test]
        fn valid_journals_roundtrip(
            names in prop::collection::btree_set(safe_name(), 1..6),
            copied in prop::collection::vec(any::<bool>(), 6),
            commit in any::<bool>(),
        ) {
            let names: Vec<String> = names.into_iter().collect();
            let j = if commit {
                committed_with_cleanup(&names, &copied)
            } else {
                failed_with_cleanup()
            };
            let back: Journal = serde_json::from_str(&serde_json::to_string(&j).unwrap()).unwrap();
            prop_assert_eq!(back, j);
        }
    }
}

// ---------- F2: annullamento dello snapshot e ordine del rollback ----------

/// Journal in `RollingBack` con snapshot di `mods` e apply su `mods`, entrambi `Done`.
fn rolling_back_with_done_pair() -> (Journal, u64, u64) {
    let (j, snapshot) = snapshot_mods(applying());
    let (j, apply) = apply_mods(j);
    let j = j
        .mark(snapshot, OpStatus::Done)
        .unwrap()
        .mark(apply, OpStatus::Done)
        .unwrap()
        .transition(TxnEvent::Abort, at(5))
        .unwrap();
    (j, snapshot, apply)
}

/// Il journal restituito dal mutatore deve rileggersi uguale (contratto del motore).
fn assert_reads_back(j: &Journal) {
    let back: Journal = serde_json::from_value(value_of(j)).unwrap();
    assert_eq!(&back, j);
}

#[test]
fn undoing_snapshot_before_done_apply_is_rejected() {
    let (j, snapshot, _apply) = rolling_back_with_done_pair();
    let err = j.mark(snapshot, OpStatus::Undone).unwrap_err();
    assert!(matches!(
        err,
        DomainError::InvalidJournal {
            reason: JournalReason::SnapshotUndoneBeforeDependentApply,
            seq: Some(seq),
        } if seq == snapshot
    ));
}

#[test]
fn undoing_snapshot_under_pending_intent_apply_is_rejected() {
    let (j, snapshot) = snapshot_mods(applying());
    let (j, _apply) = apply_mods(j);
    let j = j.transition(TxnEvent::Abort, at(5)).unwrap();
    let err = j.mark(snapshot, OpStatus::Undone).unwrap_err();
    assert!(matches!(
        err,
        DomainError::InvalidJournal {
            reason: JournalReason::SnapshotUndoneBeforeDependentApply,
            ..
        }
    ));
}

#[test]
fn rollback_order_undo_apply_then_snapshot_is_accepted_and_reads_back() {
    let (j, snapshot, apply) = rolling_back_with_done_pair();
    let j = j
        .mark(apply, OpStatus::Undone)
        .unwrap()
        .mark(snapshot, OpStatus::Undone)
        .unwrap();
    assert_reads_back(&j);
}

#[test]
fn undoing_one_of_two_covering_snapshots_is_accepted_when_other_covers() {
    let (j, snapshot_mods_seq) = snapshot_mods(applying());
    let (j, snapshot_child) = j
        .push_op(
            Phase::Snapshot,
            JournalOpKind::Move {
                from: rel("mods/x"),
                to: own("snapshot/mods/x"),
            },
            existed(),
        )
        .unwrap();
    let (j, apply) = j
        .push_op(
            Phase::Apply,
            JournalOpKind::Move {
                from: own("staging/mods/x"),
                to: rel("mods/x"),
            },
            PreState::new(Observed::Dir, Observed::Dir),
        )
        .unwrap();
    let j = j
        .mark(snapshot_mods_seq, OpStatus::Done)
        .unwrap()
        .mark(snapshot_child, OpStatus::Done)
        .unwrap()
        .mark(apply, OpStatus::Done)
        .unwrap()
        .transition(TxnEvent::Abort, at(5))
        .unwrap();
    let j = j.mark(snapshot_child, OpStatus::Undone).unwrap();
    assert_reads_back(&j);
}

// ---------- Proprietà: ogni journal accettato dai mutatori supera la lettura ----------

mod mutators_read_back {
    use super::*;
    use proptest::prelude::*;

    const PROPERTY_CASES: u32 = 512;
    const MAX_ACTIONS: usize = 40;
    /// Transizioni di avanzamento iniziali delle sequenze guidate: Created -> Preparing -> Prepared -> Applying.
    const GUIDED_PREFIX: usize = 3;
    /// Coda casuale dopo lo scenario di annullamento guidato.
    const ROLLBACK_TAIL: usize = 8;
    /// Selettori di evento sotto questa soglia preferiscono gli eventi di avanzamento.
    const PHASES: [Phase; 4] = [Phase::Snapshot, Phase::Apply, Phase::Purge, Phase::Cleanup];
    /// Fasi pesate: le operazioni sull'istanza sono quelle che il journal deve rileggere, Purge e
    /// Cleanup si ammettono solo in stati terminali e vengono proposti meno spesso.
    const PHASE_MIX: [usize; 8] = [0, 0, 0, 1, 1, 1, 2, 3];
    const SNAPSHOT_STATUSES: [SnapshotStatus; 3] = [
        SnapshotStatus::Retained,
        SnapshotStatus::PurgePending,
        SnapshotStatus::Purged,
    ];
    const OP_STATUSES: [OpStatus; 3] = [OpStatus::Intent, OpStatus::Done, OpStatus::Undone];
    const OBSERVED: [Observed; 3] = [Observed::Absent, Observed::File { size: 3 }, Observed::Dir];

    /// Percorsi dell'istanza: insieme piccolo e sovrapposto, più il percorso riservato.
    fn instance_paths() -> Vec<RelPath> {
        vec![
            rel("mods"),
            rel("mods/x"),
            rel("config"),
            rel("scripts"),
            rel(".gtnh-updater/instance.json"),
        ]
    }

    /// Destinazioni proprie dello snapshot e dello staging, della tmp e della baseline.
    fn own_paths() -> Vec<RelPath> {
        vec![
            own("snapshot/mods"),
            own("snapshot/mods/x"),
            own("snapshot/config"),
            own("staging/mods"),
            own("staging/mods/x"),
            own("staging/config"),
            own("tmp/a"),
            own("baseline/cfg"),
        ]
    }

    /// Percorsi dello snapshot precedente, da cancellare nel purge.
    fn previous_paths() -> Vec<RelPath> {
        let previous = txn_dir(TxnId::parse(PREV).unwrap());
        vec![
            previous.join(&rel("snapshot")),
            previous.join(&rel("snapshot/mods")),
        ]
    }

    /// Operazione con percorsi coerenti con la fase (`wellformed`) oppure libera, per esercitare
    /// anche i rifiuti. Gli indici scelgono il percorso modulo la lunghezza dell'insieme.
    #[derive(Debug, Clone, Copy)]
    struct PushSpec {
        phase: usize,
        kind: usize,
        from: usize,
        to: usize,
        pre_from: usize,
        pre_to: usize,
        wellformed: bool,
    }

    /// Come scegliere l'evento di una transizione, in base allo stato attuale.
    #[derive(Debug, Clone, Copy)]
    enum Step {
        /// Un evento di avanzamento legale (mai `Abort`, se possibile).
        Progress,
        /// `Abort` se legale, cioè in `Applying`; altrimenti come `Progress`.
        AbortWhenApplying,
        /// Uno degli eventi legali, scelto per indice.
        Any(usize),
        /// Un evento qualsiasi, anche illegale nello stato attuale.
        Illegal(usize),
    }

    #[derive(Debug, Clone)]
    enum Action {
        Transition {
            step: Step,
            advance_ms: i64,
        },
        Push(PushSpec),
        /// `index` sceglie un'operazione esistente (o un seq assente) modulo la lunghezza.
        Mark {
            index: usize,
            status: usize,
        },
        RecordError {
            state: usize,
            op_index: Option<usize>,
        },
        PreviousStatus(usize),
        Baseline(usize),
    }

    fn push_spec() -> impl Strategy<Value = PushSpec> {
        (
            0..PHASE_MIX.len(),
            0..4_usize,
            0..100_usize,
            0..100_usize,
            0..OBSERVED.len(),
            0..OBSERVED.len(),
            prop::bool::weighted(0.8),
        )
            .prop_map(
                |(phase, kind, from, to, pre_from, pre_to, wellformed)| PushSpec {
                    phase,
                    kind,
                    from,
                    to,
                    pre_from,
                    pre_to,
                    wellformed,
                },
            )
    }

    fn step_strategy() -> impl Strategy<Value = Step> {
        prop_oneof![
            8 => Just(Step::Progress),
            2 => Just(Step::AbortWhenApplying),
            2 => (0..ALL_EVENTS.len()).prop_map(Step::Any),
            1 => (0..ALL_EVENTS.len()).prop_map(Step::Illegal),
        ]
    }

    fn action_strategy() -> impl Strategy<Value = Action> {
        prop_oneof![
            4 => (step_strategy(), 0..5_i64)
                .prop_map(|(step, advance_ms)| Action::Transition { step, advance_ms }),
            5 => push_spec().prop_map(Action::Push),
            4 => (0..100_usize, 0..OP_STATUSES.len())
                .prop_map(|(index, status)| Action::Mark { index, status }),
            1 => (0..ALL_STATES.len(), proptest::option::of(0..100_usize))
                .prop_map(|(state, op_index)| Action::RecordError { state, op_index }),
            1 => (0..SNAPSHOT_STATUSES.len()).prop_map(Action::PreviousStatus),
            1 => (0..100_usize).prop_map(Action::Baseline),
        ]
    }

    /// Metà delle sequenze parte in modo guidato (BeginPrepare, PrepareDone, BeginApply), così la
    /// generazione raggiunge spesso `Applying`; le altre sono interamente casuali. Lunghezza massima 40.
    fn action_sequence() -> impl Strategy<Value = Vec<Action>> {
        let random = proptest::collection::vec(action_strategy(), 0..=MAX_ACTIONS);
        let guided = proptest::collection::vec(action_strategy(), 0..=MAX_ACTIONS - GUIDED_PREFIX);
        let rollback = (
            0..3_usize,
            any::<bool>(),
            1..=2_usize,
            proptest::collection::vec(action_strategy(), 0..=ROLLBACK_TAIL),
        );
        prop_oneof![
            random,
            guided.prop_map(|rest| {
                let prefix = std::iter::repeat_n(progress(), GUIDED_PREFIX);
                prefix.chain(rest).collect()
            }),
            rollback.prop_map(|(path, undo_snapshot_first, pre_to, tail)| {
                let mut actions: Vec<Action> =
                    std::iter::repeat_n(progress(), GUIDED_PREFIX).collect();
                actions.push(Action::Push(overwrite_pair_spec(path, false, pre_to)));
                actions.push(Action::Push(overwrite_pair_spec(path, true, pre_to)));
                actions.push(Action::Mark {
                    index: 0,
                    status: 1,
                });
                actions.push(Action::Mark {
                    index: 1,
                    status: 1,
                });
                actions.push(Action::Transition {
                    step: Step::AbortWhenApplying,
                    advance_ms: 0,
                });
                let undo_snapshot = Action::Mark {
                    index: 0,
                    status: 2,
                };
                let undo_apply = Action::Mark {
                    index: 1,
                    status: 2,
                };
                if undo_snapshot_first {
                    actions.extend([undo_snapshot, undo_apply]);
                } else {
                    actions.extend([undo_apply, undo_snapshot]);
                }
                actions.extend(tail);
                actions
            }),
        ]
    }

    fn progress() -> Action {
        Action::Transition {
            step: Step::Progress,
            advance_ms: 0,
        }
    }

    /// Snapshot (`apply == false`) o apply (`apply == true`) sul percorso `path`, entrambi coerenti.
    fn overwrite_pair_spec(path: usize, apply: bool, pre_to: usize) -> PushSpec {
        PushSpec {
            phase: if apply { 3 } else { 0 },
            kind: 0,
            from: path,
            to: 0,
            pre_from: 0,
            pre_to: if apply { pre_to } else { 0 },
            wellformed: true,
        }
    }

    fn start(with_previous: bool) -> Journal {
        let previous = with_previous
            .then(|| PreviousSnapshot::new(TxnId::parse(PREV).unwrap(), SnapshotStatus::Retained));
        new_journal(previous).unwrap()
    }

    /// Sceglie il percorso di sorgente e destinazione per la fase, se `wellformed`.
    fn push_paths(spec: PushSpec) -> (RelPath, RelPath) {
        let instance = instance_paths();
        let own = own_paths();
        let previous = previous_paths();
        if !spec.wellformed {
            let all: Vec<&RelPath> = instance.iter().chain(&own).chain(&previous).collect();
            let pick = |i: usize| all[i % all.len()].clone();
            return (pick(spec.from), pick(spec.to));
        }
        match PHASES[PHASE_MIX[spec.phase]] {
            Phase::Snapshot => (instance[spec.from % 3].clone(), own[spec.from % 3].clone()),
            Phase::Apply => (
                own[3 + spec.from % 3].clone(),
                instance[spec.from % 3].clone(),
            ),
            Phase::Purge => (
                previous[0].clone(),
                previous[spec.to % previous.len()].clone(),
            ),
            Phase::Cleanup => (own[6].clone(), own[6 + spec.to % 2].clone()),
        }
    }

    /// Tipo di operazione coerente con la fase, se `wellformed`; altrimenti libero.
    fn op_kind_for(phase: Phase, spec: &PushSpec) -> usize {
        match (spec.wellformed, phase) {
            (false, _) => spec.kind,
            (true, Phase::Snapshot) => spec.kind % 2,
            (true, Phase::Apply) => spec.kind % 3,
            (true, Phase::Purge | Phase::Cleanup) => 3,
        }
    }

    fn build_op(kind: usize, from: RelPath, to: RelPath) -> JournalOpKind {
        match kind {
            0 => JournalOpKind::Move { from, to },
            1 => JournalOpKind::CopyThenDelete {
                from,
                to,
                manifest: None,
            },
            2 => JournalOpKind::Write {
                path: to,
                sha256: Sha256::from_bytes([7; 32]),
            },
            _ => JournalOpKind::Delete { path: to },
        }
    }

    fn legal_events(state: TxnState) -> Vec<TxnEvent> {
        ALL_EVENTS
            .into_iter()
            .filter(|event| state.transition(*event).is_ok())
            .collect()
    }

    /// Sceglie l'evento secondo `step`. Gli eventi illegali restano possibili: il mutatore li rifiuta.
    fn pick_event(journal: &Journal, step: Step) -> TxnEvent {
        let candidates = legal_events(journal.state());
        let progress = candidates
            .iter()
            .copied()
            .find(|event| *event != TxnEvent::Abort)
            .or_else(|| candidates.first().copied())
            .unwrap_or(TxnEvent::Abort);
        match step {
            Step::Progress => progress,
            Step::AbortWhenApplying if journal.state() == TxnState::Applying => TxnEvent::Abort,
            Step::AbortWhenApplying => progress,
            Step::Any(index) if !candidates.is_empty() => candidates[index % candidates.len()],
            Step::Any(_) => progress,
            Step::Illegal(index) => ALL_EVENTS[index % ALL_EVENTS.len()],
        }
    }

    /// Esegue un'azione. Il risultato è quello del mutatore: l'errore è un rifiuto legittimo.
    fn apply_action(
        journal: Journal,
        action: &Action,
        now: Timestamp,
    ) -> Result<Journal, DomainError> {
        match action {
            Action::Transition { step, .. } => {
                let chosen = pick_event(&journal, *step);
                journal.transition(chosen, now)
            }
            Action::Push(spec) => {
                let phase = PHASES[PHASE_MIX[spec.phase]];
                let (from, to) = push_paths(*spec);
                let op = build_op(op_kind_for(phase, spec), from, to);
                let pre = PreState::new(OBSERVED[spec.pre_from], OBSERVED[spec.pre_to]);
                journal.push_op(phase, op, pre).map(|(next, _)| next)
            }
            Action::Mark { index, status } => {
                let seq = match journal.ops().get(index % (journal.ops().len() + 1)) {
                    Some(op) => op.seq(),
                    None => 1 + journal.ops().len() as u64,
                };
                journal.mark(seq, OP_STATUSES[*status])
            }
            Action::RecordError { state, op_index } => {
                let op_seq = op_index.and_then(|i| {
                    journal
                        .ops()
                        .get(i % (journal.ops().len() + 1))
                        .map(|op| op.seq())
                });
                let record = TxnErrorRecord::new(
                    now,
                    ALL_STATES[*state],
                    Some(Phase::Apply),
                    op_seq,
                    "io".to_owned(),
                    "errore di prova".to_owned(),
                    None,
                )?;
                journal.record_error(record)
            }
            Action::PreviousStatus(index) => {
                journal.with_previous_snapshot_status(SNAPSHOT_STATUSES[*index])
            }
            Action::Baseline(index) => {
                let own = own_paths();
                journal.with_baseline(own[index % own.len()].clone())
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: PROPERTY_CASES, ..ProptestConfig::default() })]

        /// Ogni journal accettato da un mutatore supera la verifica completa in lettura e la sua
        /// serializzazione si rilegge uguale. Le azioni rifiutate si scartano.
        #[test]
        fn every_journal_accepted_by_mutators_reads_back(
            with_previous in any::<bool>(),
            actions in action_sequence(),
        ) {
            let mut journal = start(with_previous);
            let mut clock_ms = 0_i64;
            for action in &actions {
                if let Action::Transition { advance_ms, .. } = action {
                    clock_ms += advance_ms;
                }
                if let Ok(next) = apply_action(journal.clone(), action, at(clock_ms)) {
                    let back: Result<Journal, _> = serde_json::from_value(value_of(&next));
                    prop_assert!(
                        back.is_ok(),
                        "il mutatore ha accettato un journal non rileggibile: {:?} dopo {:?}",
                        back.err().map(|e| e.to_string()),
                        action
                    );
                    prop_assert_eq!(back.unwrap(), next.clone());
                    journal = next;
                }
            }
        }
    }
}
