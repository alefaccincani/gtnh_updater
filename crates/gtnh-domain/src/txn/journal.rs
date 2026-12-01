//! Journal `txn.json`: dati e regole. La persistenza (tmp + fsync + rename) è nel core.
//!
//! Regole verificate a ogni modifica e dopo la deserializzazione:
//! - le operazioni sull'istanza (Snapshot, Apply) esistono solo da `Applying` in poi (P-D3);
//! - lo snapshot sposta contenuto dell'istanza nella propria `snapshot/`, l'apply porta
//!   contenuto dalla propria `staging/` all'istanza;
//! - un'operazione di apply su un percorso esistente è coperta da uno snapshot precedente,
//!   e può essere `Done` solo se quello snapshot è `Done`;
//! - `Delete` solo in uno stato terminale: Purge dello snapshot precedente dopo `Committed`
//!   (M2-D), Cleanup di `staging/` e `tmp/` (P-D1);
//! - nessun percorso dell'istanza sotto `.gtnh-updater` (M2-A).

use super::{
    JournalOp, JournalOpKind, Observed, OpStatus, Phase, PreState, TxnErrorRecord, TxnEvent,
    TxnState,
};
use crate::error::{DomainError, ValidationError};
use crate::hash::Sha256;
use crate::ids::{InstanceId, PathCase, RESERVED_TOOL_DIR, RelPath, TxnId};
use crate::snapshot::{PreviousSnapshot, SnapshotStatus};
use crate::time::Timestamp;
use std::path::PathBuf;

const SCHEMA_VERSION: u32 = 1;

/// `.gtnh-updater/txn/<id>`: directory di lavoro della transazione, dentro la radice (M2-A).
pub fn txn_dir(id: TxnId) -> RelPath {
    RelPath::from_trusted(format!("{RESERVED_TOOL_DIR}/txn/{id}"))
}

fn sub_dir(id: TxnId, name: &str) -> RelPath {
    RelPath::from_trusted(format!("{RESERVED_TOOL_DIR}/txn/{id}/{name}"))
}

/// Identità della radice verificata al recovery: path canonico **e** UUID dell'istanza (U7).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "RootRepr", into = "RootRepr")]
pub struct RootIdentity {
    canonical_path: PathBuf,
    instance_id: InstanceId,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct RootRepr {
    canonical_path: PathBuf,
    instance_id: InstanceId,
}

impl RootIdentity {
    pub fn new(canonical_path: PathBuf, instance_id: InstanceId) -> Result<Self, ValidationError> {
        if !canonical_path.is_absolute() {
            return Err(ValidationError::RootIdentity {
                reason: "il path canonico deve essere assoluto",
            });
        }
        Ok(Self {
            canonical_path,
            instance_id,
        })
    }

    pub fn canonical_path(&self) -> &std::path::Path {
        &self.canonical_path
    }

    pub fn instance_id(&self) -> InstanceId {
        self.instance_id
    }
}

impl TryFrom<RootRepr> for RootIdentity {
    type Error = ValidationError;
    fn try_from(r: RootRepr) -> Result<Self, Self::Error> {
        Self::new(r.canonical_path, r.instance_id)
    }
}

impl From<RootIdentity> for RootRepr {
    fn from(r: RootIdentity) -> Self {
        Self {
            canonical_path: r.canonical_path,
            instance_id: r.instance_id,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TxnKind {
    Update,
    /// Revert dell'ultimo update: a sua volta una transazione annullabile.
    Revert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StateChange {
    pub state: TxnState,
    pub at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "JournalRepr", into = "JournalRepr")]
pub struct Journal {
    schema_version: u32,
    txn_id: TxnId,
    tool_version: String,
    created_at: Timestamp,
    root: RootIdentity,
    kind: TxnKind,
    plan_digest: Sha256,
    state: TxnState,
    state_history: Vec<StateChange>,
    ops: Vec<JournalOp>,
    errors: Vec<TxnErrorRecord>,
    previous_snapshot: Option<PreviousSnapshot>,
    /// P-B1: baseline delle config installata da questa transazione.
    baseline: Option<RelPath>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct JournalRepr {
    schema_version: u32,
    txn_id: TxnId,
    tool_version: String,
    created_at: Timestamp,
    root: RootIdentity,
    kind: TxnKind,
    plan_digest: Sha256,
    state: TxnState,
    state_history: Vec<StateChange>,
    ops: Vec<JournalOp>,
    errors: Vec<TxnErrorRecord>,
    previous_snapshot: Option<PreviousSnapshot>,
    baseline: Option<RelPath>,
}

fn invalid(reason: &'static str, seq: Option<u64>) -> DomainError {
    DomainError::InvalidJournal { reason, seq }
}

impl Journal {
    pub fn new(
        txn_id: TxnId,
        tool_version: String,
        created_at: Timestamp,
        root: RootIdentity,
        kind: TxnKind,
        plan_digest: Sha256,
        previous_snapshot: Option<PreviousSnapshot>,
    ) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            txn_id,
            tool_version,
            created_at,
            root,
            kind,
            plan_digest,
            state: TxnState::Created,
            state_history: vec![StateChange {
                state: TxnState::Created,
                at: created_at,
            }],
            ops: Vec::new(),
            errors: Vec::new(),
            previous_snapshot,
            baseline: None,
        }
    }

    pub fn txn_id(&self) -> TxnId {
        self.txn_id
    }

    pub fn txn_dir(&self) -> RelPath {
        txn_dir(self.txn_id)
    }

    pub fn root(&self) -> &RootIdentity {
        &self.root
    }

    pub fn kind(&self) -> TxnKind {
        self.kind
    }

    pub fn plan_digest(&self) -> Sha256 {
        self.plan_digest
    }

    pub fn state(&self) -> TxnState {
        self.state
    }

    pub fn state_history(&self) -> &[StateChange] {
        &self.state_history
    }

    pub fn ops(&self) -> &[JournalOp] {
        &self.ops
    }

    pub fn errors(&self) -> &[TxnErrorRecord] {
        &self.errors
    }

    pub fn previous_snapshot(&self) -> Option<PreviousSnapshot> {
        self.previous_snapshot
    }

    pub fn baseline(&self) -> Option<&RelPath> {
        self.baseline.as_ref()
    }

    /// Applica un evento della macchina a stati con i vincoli sulle operazioni.
    pub fn transition(self, event: TxnEvent, at: Timestamp) -> Result<Self, DomainError> {
        let next = self.state.transition(event)?;
        let instance_ops = || self.ops.iter().filter(|o| o.phase().touches_instance());
        if next == TxnState::Committed && instance_ops().any(|o| o.status() != OpStatus::Done) {
            return Err(invalid("commit con operazioni non completate", None));
        }
        if next == TxnState::RolledBack && instance_ops().any(|o| o.status() != OpStatus::Undone) {
            return Err(invalid(
                "rollback concluso con operazioni non annullate",
                None,
            ));
        }
        let mut state_history = self.state_history.clone();
        state_history.push(StateChange { state: next, at });
        Ok(Self {
            state: next,
            state_history,
            ..self
        })
    }

    /// Registra un'operazione come `Intent` e restituisce il suo numero di sequenza.
    pub fn push_op(
        self,
        phase: Phase,
        op: JournalOpKind,
        pre: PreState,
    ) -> Result<(Self, u64), DomainError> {
        let seq = self.next_seq();
        self.check_phase_allowed(phase, seq)?;
        self.check_op_shape(phase, &op, seq)?;
        if phase == Phase::Apply && pre.to() != Observed::Absent {
            self.covering_snapshot(op.destination())
                .ok_or_else(|| DomainError::UnprotectedOp {
                    path: op.destination().clone(),
                    seq: Some(seq),
                })?;
        }
        let mut ops = self.ops.clone();
        ops.push(JournalOp::new(seq, phase, op, pre));
        Ok((Self { ops, ..self }, seq))
    }

    /// Aggiorna lo stato di un'operazione. `Undone` è definitivo.
    pub fn mark(self, seq: u64, status: OpStatus) -> Result<Self, DomainError> {
        let index = self
            .ops
            .iter()
            .position(|o| o.seq() == seq)
            .ok_or_else(|| invalid("operazione inesistente", Some(seq)))?;
        let op = &self.ops[index];
        self.check_status_change(op, status)?;
        let mut ops = self.ops.clone();
        ops[index] = op.clone().with_status(status);
        Ok(Self { ops, ..self })
    }

    /// Gli errori sono append-only (M2-D).
    pub fn record_error(self, error: TxnErrorRecord) -> Self {
        let mut errors = self.errors.clone();
        errors.push(error);
        Self { errors, ..self }
    }

    pub fn with_previous_snapshot_status(
        self,
        status: SnapshotStatus,
    ) -> Result<Self, DomainError> {
        let previous = self
            .previous_snapshot
            .ok_or_else(|| invalid("nessuno snapshot precedente", None))?;
        if !previous.status().can_become(status) {
            return Err(invalid(
                "cambio di stato dello snapshot precedente non ammesso",
                None,
            ));
        }
        if status != SnapshotStatus::Retained && self.state != TxnState::Committed {
            return Err(invalid(
                "purge dello snapshot precedente prima del commit",
                None,
            ));
        }
        Ok(Self {
            previous_snapshot: Some(previous.with_status(status)),
            ..self
        })
    }

    pub fn with_baseline(self, path: RelPath) -> Result<Self, DomainError> {
        self.check_baseline(&path)?;
        Ok(Self {
            baseline: Some(path),
            ..self
        })
    }

    fn next_seq(&self) -> u64 {
        self.ops.last().map_or(1, |o| o.seq() + 1)
    }

    fn own(&self, name: &str) -> RelPath {
        sub_dir(self.txn_id, name)
    }

    fn is_own(&self, path: &RelPath, name: &str) -> bool {
        path.is_same_or_under(&self.own(name), PathCase::Sensitive)
    }

    fn check_phase_allowed(&self, phase: Phase, seq: u64) -> Result<(), DomainError> {
        let allowed = match phase {
            Phase::Snapshot | Phase::Apply => self.state == TxnState::Applying,
            Phase::Purge => {
                self.state == TxnState::Committed
                    && self
                        .previous_snapshot
                        .is_some_and(|p| p.status() == SnapshotStatus::PurgePending)
            }
            Phase::Cleanup => self.state.is_terminal(),
        };
        if allowed {
            Ok(())
        } else {
            Err(invalid("fase non ammessa nello stato attuale", Some(seq)))
        }
    }

    /// Regole che non dipendono dallo stato: tipo di operazione e percorsi ammessi per fase.
    fn check_op_shape(
        &self,
        phase: Phase,
        op: &JournalOpKind,
        seq: u64,
    ) -> Result<(), DomainError> {
        let reserved = |path: &RelPath| -> Result<(), DomainError> {
            if path.is_reserved() {
                Err(DomainError::ReservedPath { path: path.clone() })
            } else {
                Ok(())
            }
        };
        match (phase, op) {
            (Phase::Snapshot, JournalOpKind::Move { from, to })
            | (Phase::Snapshot, JournalOpKind::CopyThenDelete { from, to, .. }) => {
                reserved(from)?;
                if !self.is_own(to, "snapshot") {
                    return Err(invalid(
                        "lo snapshot deve finire nella propria snapshot/",
                        Some(seq),
                    ));
                }
                Ok(())
            }
            (Phase::Apply, JournalOpKind::Move { from, to })
            | (Phase::Apply, JournalOpKind::CopyThenDelete { from, to, .. }) => {
                reserved(to)?;
                if !self.is_own(from, "staging") {
                    return Err(invalid(
                        "l'apply deve partire dalla propria staging/",
                        Some(seq),
                    ));
                }
                Ok(())
            }
            (Phase::Apply, JournalOpKind::Write { path, .. }) => reserved(path),
            (Phase::Purge, JournalOpKind::Delete { path }) => {
                let previous = self
                    .previous_snapshot
                    .map(|p| txn_dir(p.txn_id()))
                    .ok_or_else(|| invalid("purge senza snapshot precedente", Some(seq)))?;
                if path.is_same_or_under(&previous, PathCase::Sensitive) {
                    Ok(())
                } else {
                    Err(invalid(
                        "il purge riguarda solo lo snapshot precedente",
                        Some(seq),
                    ))
                }
            }
            (Phase::Cleanup, JournalOpKind::Delete { path }) => {
                if self.is_own(path, "staging") || self.is_own(path, "tmp") {
                    Ok(())
                } else {
                    Err(invalid(
                        "il cleanup riguarda solo staging/ e tmp/",
                        Some(seq),
                    ))
                }
            }
            _ => Err(invalid("operazione non ammessa in questa fase", Some(seq))),
        }
    }

    /// Prima operazione di snapshot, non annullata, che copre `path` (case-insensitive).
    fn covering_snapshot(&self, path: &RelPath) -> Option<&JournalOp> {
        self.ops.iter().find(|o| {
            o.phase() == Phase::Snapshot
                && o.status() != OpStatus::Undone
                && o.op()
                    .source()
                    .is_some_and(|src| path.is_same_or_under(src, PathCase::Insensitive))
        })
    }

    fn check_status_change(&self, op: &JournalOp, status: OpStatus) -> Result<(), DomainError> {
        let seq = Some(op.seq());
        let legal = matches!(
            (op.status(), status),
            (OpStatus::Intent, OpStatus::Done)
                | (OpStatus::Done, OpStatus::Done)
                | (OpStatus::Intent | OpStatus::Done, OpStatus::Undone)
                | (OpStatus::Undone, OpStatus::Undone)
        );
        if !legal {
            return Err(invalid("cambio di stato dell'operazione non ammesso", seq));
        }
        if status == OpStatus::Undone && !op.phase().touches_instance() {
            return Err(invalid("una cancellazione definitiva non si annulla", seq));
        }
        if status == OpStatus::Undone && self.state != TxnState::RollingBack {
            return Err(invalid("annullamento fuori dal rollback", seq));
        }
        if status == OpStatus::Done
            && op.phase().touches_instance()
            && self.state != TxnState::Applying
        {
            return Err(invalid("operazione sull'istanza fuori da Applying", seq));
        }
        if status == OpStatus::Done
            && op.phase() == Phase::Apply
            && op.pre().to() != Observed::Absent
        {
            let covered = self
                .covering_snapshot(op.op().destination())
                .is_some_and(|s| s.status() == OpStatus::Done);
            if !covered {
                return Err(DomainError::UnprotectedOp {
                    path: op.op().destination().clone(),
                    seq,
                });
            }
        }
        Ok(())
    }

    fn check_baseline(&self, path: &RelPath) -> Result<(), DomainError> {
        if self.is_own(path, "baseline") {
            Ok(())
        } else {
            Err(invalid(
                "la baseline sta nella propria baseline/ (P-B1)",
                None,
            ))
        }
    }

    /// Verifica completa, usata dopo la deserializzazione.
    fn validate(&self) -> Result<(), DomainError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(invalid("schema_version non supportata", None));
        }
        let history_ok = self.state_history.first().map(|c| c.state) == Some(TxnState::Created)
            && self.state_history.last().map(|c| c.state) == Some(self.state);
        if !history_ok {
            return Err(invalid("cronologia degli stati incoerente", None));
        }
        for (index, op) in self.ops.iter().enumerate() {
            let expected = u64::try_from(index).map_or(u64::MAX, |i| i + 1);
            if op.seq() != expected {
                return Err(invalid(
                    "numeri di sequenza non consecutivi",
                    Some(op.seq()),
                ));
            }
            self.check_op_shape(op.phase(), op.op(), op.seq())?;
            self.validate_op_against_state(op)?;
        }
        if let Some(path) = &self.baseline {
            self.check_baseline(path)?;
        }
        Ok(())
    }

    fn validate_op_against_state(&self, op: &JournalOp) -> Result<(), DomainError> {
        let seq = Some(op.seq());
        let state = self.state;
        if op.phase().touches_instance() {
            let ok = match state {
                TxnState::Created | TxnState::Preparing | TxnState::Prepared | TxnState::Failed => {
                    false
                }
                TxnState::Committed => op.status() == OpStatus::Done,
                TxnState::RolledBack => op.status() == OpStatus::Undone,
                TxnState::Applying => op.status() != OpStatus::Undone,
                TxnState::RollingBack => true,
            };
            if !ok {
                return Err(invalid(
                    "operazione sull'istanza incoerente con lo stato",
                    seq,
                ));
            }
        } else if !state.is_terminal()
            || (op.phase() == Phase::Purge && state != TxnState::Committed)
        {
            return Err(invalid(
                "cancellazione definitiva fuori da uno stato terminale",
                seq,
            ));
        }
        if op.phase() == Phase::Apply
            && op.status() == OpStatus::Done
            && op.pre().to() != Observed::Absent
        {
            let covered = self
                .covering_snapshot(op.op().destination())
                .is_some_and(|s| s.status() == OpStatus::Done);
            if !covered {
                return Err(DomainError::UnprotectedOp {
                    path: op.op().destination().clone(),
                    seq,
                });
            }
        }
        Ok(())
    }
}

impl TryFrom<JournalRepr> for Journal {
    type Error = DomainError;
    fn try_from(r: JournalRepr) -> Result<Self, Self::Error> {
        let journal = Self {
            schema_version: r.schema_version,
            txn_id: r.txn_id,
            tool_version: r.tool_version,
            created_at: r.created_at,
            root: r.root,
            kind: r.kind,
            plan_digest: r.plan_digest,
            state: r.state,
            state_history: r.state_history,
            ops: r.ops,
            errors: r.errors,
            previous_snapshot: r.previous_snapshot,
            baseline: r.baseline,
        };
        journal.validate()?;
        Ok(journal)
    }
}

impl From<Journal> for JournalRepr {
    fn from(j: Journal) -> Self {
        Self {
            schema_version: j.schema_version,
            txn_id: j.txn_id,
            tool_version: j.tool_version,
            created_at: j.created_at,
            root: j.root,
            kind: j.kind,
            plan_digest: j.plan_digest,
            state: j.state,
            state_history: j.state_history,
            ops: j.ops,
            errors: j.errors,
            previous_snapshot: j.previous_snapshot,
            baseline: j.baseline,
        }
    }
}
