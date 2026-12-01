//! Letture di journal manomessi: `validate` restituisce il motivo tipizzato della regola violata.

use super::{Journal, JournalRepr, RootIdentity, TxnKind, txn_dir};
use crate::error::{DomainError, JournalReason};
use crate::hash::Sha256;
use crate::ids::{InstanceId, RelPath, TxnId};
use crate::snapshot::{PreviousSnapshot, SnapshotStatus};
use crate::time::Timestamp;
use crate::txn::{JournalOpKind, Observed, OpStatus, Phase, PreState, TxnEvent};
use serde_json::{Value, json};

const TXN: &str = "6f1c2a4e-8b0d-4c3e-9a55-0d2f4e6a7b8c";
const PREVIOUS: &str = "11111111-2222-4333-8444-555555555555";

fn rel(s: &str) -> RelPath {
    RelPath::parse(s).unwrap()
}

fn own(sub: &str) -> RelPath {
    txn_dir(TxnId::parse(TXN).unwrap()).join(&rel(sub))
}

fn at(n: i64) -> Timestamp {
    Timestamp::from_unix_millis(n)
}

fn existed() -> PreState {
    PreState::new(Observed::Dir, Observed::Absent)
}

/// Journal in `Applying`, senza operazioni.
fn applying() -> Journal {
    let previous = PreviousSnapshot::new(TxnId::parse(PREVIOUS).unwrap(), SnapshotStatus::Retained);
    let root = RootIdentity::new(
        std::env::temp_dir().join("srv"),
        InstanceId::parse(PREVIOUS).unwrap(),
    )
    .unwrap();
    Journal::new(
        TxnId::parse(TXN).unwrap(),
        "0.1.0".to_owned(),
        at(0),
        root,
        TxnKind::Update,
        Sha256::from_bytes([1; 32]),
        Some(previous),
    )
    .unwrap()
    .transition(TxnEvent::BeginPrepare, at(1))
    .unwrap()
    .transition(TxnEvent::PrepareDone, at(2))
    .unwrap()
    .transition(TxnEvent::BeginApply, at(3))
    .unwrap()
}

/// Journal in `Applying` con snapshot di `mods` e apply `Intent` su `mods` (destinazione occupata).
fn applying_with_intent_overwrite() -> Journal {
    let (j, _snapshot) = applying()
        .push_op(
            Phase::Snapshot,
            JournalOpKind::Move {
                from: rel("mods"),
                to: own("snapshot/mods"),
            },
            existed(),
        )
        .unwrap();
    let (j, _apply) = j
        .push_op(
            Phase::Apply,
            JournalOpKind::Move {
                from: own("staging/mods"),
                to: rel("mods"),
            },
            PreState::new(Observed::Dir, Observed::Dir),
        )
        .unwrap();
    j
}

/// Journal `Committed` valido: snapshot e apply completati, cronologia di cinque stati.
fn committed() -> Journal {
    let (j, snapshot) = applying()
        .push_op(
            Phase::Snapshot,
            JournalOpKind::Move {
                from: rel("mods"),
                to: own("snapshot/mods"),
            },
            existed(),
        )
        .unwrap();
    let (j, apply) = j
        .push_op(
            Phase::Apply,
            JournalOpKind::Move {
                from: own("staging/mods"),
                to: rel("mods"),
            },
            PreState::new(Observed::Dir, Observed::Dir),
        )
        .unwrap();
    j.mark(snapshot, OpStatus::Done)
        .unwrap()
        .mark(apply, OpStatus::Done)
        .unwrap()
        .transition(TxnEvent::Commit, at(9))
        .unwrap()
}

/// Come `committed`, con lo snapshot precedente in `PurgePending` e il purge completato.
fn committed_with_purge() -> Journal {
    let (j, seq) = committed()
        .with_previous_snapshot_status(SnapshotStatus::PurgePending)
        .unwrap()
        .push_op(
            Phase::Purge,
            JournalOpKind::Delete {
                path: txn_dir(TxnId::parse(PREVIOUS).unwrap()).join(&rel("snapshot")),
            },
            existed(),
        )
        .unwrap();
    j.mark(seq, OpStatus::Done).unwrap()
}

fn value_of(journal: &Journal) -> Value {
    serde_json::to_value(journal).unwrap()
}

/// Ricostruisce il journal dal JSON manomesso e restituisce l'errore di validazione.
fn rejection(value: Value) -> DomainError {
    let repr: JournalRepr = serde_json::from_value(value).unwrap();
    Journal::try_from(repr).expect_err("il journal manomesso deve essere rifiutato")
}

#[test]
fn valid_journal_is_accepted_when_read_back() {
    let value = value_of(&committed_with_purge());
    let repr: JournalRepr = serde_json::from_value(value).unwrap();
    assert!(Journal::try_from(repr).is_ok());
}

#[test]
fn sequence_gap_reports_seq_gap() {
    let mut value = value_of(&committed());
    value["ops"][0]["seq"] = json!(2);
    assert!(matches!(
        rejection(value),
        DomainError::InvalidJournal {
            reason: JournalReason::SeqGap,
            ..
        }
    ));
}

#[test]
fn skipped_state_reports_history_step_not_allowed() {
    let mut value = value_of(&committed());
    let history = value["state_history"].as_array_mut().unwrap();
    // Created -> Prepared non è un passo della macchina a stati.
    history.remove(1);
    assert!(matches!(
        rejection(value),
        DomainError::InvalidJournal {
            reason: JournalReason::HistoryStepNotAllowed,
            ..
        }
    ));
}

#[test]
fn decreasing_timestamp_reports_timestamp_decreasing() {
    let mut value = value_of(&committed());
    // Preparing (istante 9) prima di Prepared (istante 2).
    value["state_history"][1]["at"] = value["state_history"][4]["at"].clone();
    assert!(matches!(
        rejection(value),
        DomainError::InvalidJournal {
            reason: JournalReason::TimestampDecreasing,
            ..
        }
    ));
}

#[test]
fn purge_without_confirmation_reports_purge_not_confirmed() {
    let mut value = value_of(&committed_with_purge());
    value["previous_snapshot"]["status"] = json!("retained");
    assert!(matches!(
        rejection(value),
        DomainError::InvalidJournal {
            reason: JournalReason::PurgeNotConfirmed,
            ..
        }
    ));
}

#[test]
fn own_transaction_as_previous_reports_previous_snapshot_same_txn() {
    let mut value = value_of(&committed());
    value["previous_snapshot"]["txn_id"] = json!(TXN);
    assert!(matches!(
        rejection(value),
        DomainError::InvalidJournal {
            reason: JournalReason::PreviousSnapshotSameTxn,
            ..
        }
    ));
}

/// F1: un Apply `Intent` che sovrascrive un percorso richiede uno snapshot coprente non annullato,
/// anche in lettura. La sonda cambia il percorso dello snapshot da `mods` a `config`.
#[test]
fn intent_overwrite_without_covering_snapshot_is_rejected_when_read() {
    let mut value = value_of(&applying_with_intent_overwrite());
    assert_eq!(value["ops"][0]["op"]["move"]["from"], json!("mods"));
    value["ops"][0]["op"]["move"]["from"] = json!("config");
    assert!(matches!(
        rejection(value),
        DomainError::UnprotectedOp { seq: Some(2), .. }
    ));
}

/// Controllo inverso: il mutatore rifiuta un apply su `config` coperto solo da uno snapshot di
/// `mods`, e la lettura del journal equivalente deve rifiutarlo allo stesso modo.
#[test]
fn overwrite_rejected_by_mutator_is_rejected_when_read() {
    let (snapshot_only, _) = applying()
        .push_op(
            Phase::Snapshot,
            JournalOpKind::Move {
                from: rel("mods"),
                to: own("snapshot/mods"),
            },
            existed(),
        )
        .unwrap();
    let refused = snapshot_only.clone().push_op(
        Phase::Apply,
        JournalOpKind::Move {
            from: own("staging/config"),
            to: rel("config"),
        },
        PreState::new(Observed::Dir, Observed::Dir),
    );
    assert!(matches!(refused, Err(DomainError::UnprotectedOp { .. })));

    let mut value = value_of(&applying_with_intent_overwrite());
    value["ops"][1]["op"]["move"]["from"] = json!(own("staging/config").to_string());
    value["ops"][1]["op"]["move"]["to"] = json!("config");
    assert!(matches!(
        rejection(value),
        DomainError::UnprotectedOp { seq: Some(2), .. }
    ));
}
