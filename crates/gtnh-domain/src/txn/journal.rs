//! Journal `txn.json`: dati e regole. La persistenza (tmp + fsync + rename) è nel core.
//!
//! Regole verificate a ogni modifica e dopo la deserializzazione:
//! - le operazioni sull'istanza (Snapshot, Apply) esistono solo da `Applying` in poi (P-D3);
//! - lo snapshot sposta contenuto dell'istanza nella propria `snapshot/`, l'apply porta
//!   contenuto dalla propria `staging/` all'istanza;
//! - un'operazione di apply su un percorso esistente è coperta da uno snapshot precedente,
//!   e può essere `Done` solo se almeno uno snapshot coprente è `Done`;
//! - `Delete` solo in uno stato terminale: Purge dello snapshot precedente dopo `Committed`
//!   con conferma (M2-D, U5), Cleanup di `staging/` e `tmp/` (P-D1);
//! - `.gtnh-updater` è riservato come primo segmento alla radice dell'istanza (M2-A): nessun
//!   percorso dell'istanza può iniziare con quel segmento;
//! - la cronologia degli stati segue la macchina a stati, con istanti non decrescenti.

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
const FIRST_SEQ: u64 = 1;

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

/// Ingresso nella cronologia degli stati. Transizioni e istanti sono verificati da
/// `Journal::transition` e `Journal::validate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StateChange {
    state: TxnState,
    at: Timestamp,
}

impl StateChange {
    pub(crate) fn new(state: TxnState, at: Timestamp) -> Self {
        Self { state, at }
    }

    pub fn state(&self) -> TxnState {
        self.state
    }

    pub fn at(&self) -> Timestamp {
        self.at
    }
}

/// Journal validato: ogni costruzione e ogni deserializzazione passano da `validate`.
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

fn check_previous_snapshot(
    txn_id: TxnId,
    previous: Option<PreviousSnapshot>,
) -> Result<(), DomainError> {
    match previous {
        Some(p) if p.txn_id() == txn_id => Err(invalid(
            "snapshot precedente della stessa transazione",
            None,
        )),
        _ => Ok(()),
    }
}

/// Un'operazione che sovrascrive un percorso esistente (apply su destinazione occupata).
fn overwrites(phase: Phase, pre: PreState) -> bool {
    phase == Phase::Apply && pre.to() != Observed::Absent
}

/// Lo snapshot può coprire un percorso: non annullato, e completato se `must_be_done`.
fn is_usable_snapshot(op: &JournalOp, must_be_done: bool) -> bool {
    match (must_be_done, op.status()) {
        (true, OpStatus::Done) | (false, OpStatus::Intent | OpStatus::Done) => true,
        (true, OpStatus::Intent | OpStatus::Undone) | (false, OpStatus::Undone) => false,
    }
}

fn ensure_not_reserved(path: &RelPath) -> Result<(), DomainError> {
    if path.is_reserved() {
        Err(DomainError::ReservedPath { path: path.clone() })
    } else {
        Ok(())
    }
}

fn not_allowed(seq: u64) -> DomainError {
    invalid("operazione non ammessa in questa fase", Some(seq))
}

/// Il numero di sequenza atteso alla posizione `index` (0-based), se rappresentabile.
fn expected_seq(index: usize) -> Option<u64> {
    u64::try_from(index).ok()?.checked_add(FIRST_SEQ)
}

/// Un passo della cronologia: lo stato successivo deve essere raggiungibile con un evento,
/// e l'istante non può tornare indietro.
fn check_history_step(prev: &StateChange, next: &StateChange) -> Result<(), DomainError> {
    if next.at() < prev.at() {
        return Err(invalid("timestamp decrescente", None));
    }
    if !prev.state().leads_to(next.state()) {
        return Err(invalid("passaggio di stato non ammesso", None));
    }
    Ok(())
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
    ) -> Result<Self, DomainError> {
        check_previous_snapshot(txn_id, previous_snapshot)?;
        Ok(Self {
            schema_version: SCHEMA_VERSION,
            txn_id,
            tool_version,
            created_at,
            root,
            kind,
            plan_digest,
            state: TxnState::Created,
            state_history: vec![StateChange::new(TxnState::Created, created_at)],
            ops: Vec::new(),
            errors: Vec::new(),
            previous_snapshot,
            baseline: None,
        })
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
        self.check_not_before_last(at)?;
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
        let mut state_history = self.state_history;
        state_history.push(StateChange::new(next, at));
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
        let seq = self.next_seq()?;
        self.check_phase_allowed(phase, seq)?;
        self.check_op_shape(phase, &op, seq)?;
        if overwrites(phase, pre) {
            self.ensure_covered(op.destination(), Some(seq), false)?;
        }
        let mut ops = self.ops;
        ops.push(JournalOp::new(seq, phase, op, pre));
        Ok((Self { ops, ..self }, seq))
    }

    /// Aggiorna lo stato di un'operazione. `Undone` è definitivo.
    pub fn mark(self, seq: u64, status: OpStatus) -> Result<Self, DomainError> {
        let (index, current) = self
            .ops
            .iter()
            .enumerate()
            .find(|(_, o)| o.seq() == seq)
            .ok_or_else(|| invalid("operazione inesistente", Some(seq)))?;
        self.check_status_change(current, status)?;
        let updated = current.clone().with_status(status);
        let mut ops = self.ops;
        let slot = ops
            .get_mut(index)
            .ok_or_else(|| invalid("operazione inesistente", Some(seq)))?;
        *slot = updated;
        Ok(Self { ops, ..self })
    }

    /// Gli errori sono append-only (M2-D): l'errore deve riferirsi a un'operazione presente
    /// e a uno stato già attraversato.
    pub fn record_error(self, error: TxnErrorRecord) -> Result<Self, DomainError> {
        self.check_error_record(&error)?;
        let mut errors = self.errors;
        errors.push(error);
        Ok(Self { errors, ..self })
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

    fn next_seq(&self) -> Result<u64, DomainError> {
        match self.ops.last() {
            None => Ok(FIRST_SEQ),
            Some(last) => last
                .seq()
                .checked_add(1)
                .ok_or_else(|| invalid("numero di sequenza esaurito", Some(last.seq()))),
        }
    }

    fn own(&self, name: &str) -> RelPath {
        sub_dir(self.txn_id, name)
    }

    fn is_own(&self, path: &RelPath, name: &str) -> bool {
        path.is_same_or_under(&self.own(name), PathCase::Sensitive)
    }

    fn check_not_before_last(&self, at: Timestamp) -> Result<(), DomainError> {
        if self.state_history.last().is_some_and(|last| at < last.at()) {
            return Err(invalid("timestamp decrescente", None));
        }
        Ok(())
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
        match phase {
            Phase::Snapshot => self.check_snapshot_shape(op, seq),
            Phase::Apply => self.check_apply_shape(op, seq),
            Phase::Purge => self.check_purge_shape(op, seq),
            Phase::Cleanup => self.check_cleanup_shape(op, seq),
        }
    }

    fn check_snapshot_shape(&self, op: &JournalOpKind, seq: u64) -> Result<(), DomainError> {
        match op {
            JournalOpKind::Move { from, to } | JournalOpKind::CopyThenDelete { from, to, .. } => {
                ensure_not_reserved(from)?;
                if self.is_own(to, "snapshot") {
                    Ok(())
                } else {
                    Err(invalid(
                        "lo snapshot deve finire nella propria snapshot/",
                        Some(seq),
                    ))
                }
            }
            JournalOpKind::Write { .. } | JournalOpKind::Delete { .. } => Err(not_allowed(seq)),
        }
    }

    fn check_apply_shape(&self, op: &JournalOpKind, seq: u64) -> Result<(), DomainError> {
        match op {
            JournalOpKind::Move { from, to } | JournalOpKind::CopyThenDelete { from, to, .. } => {
                ensure_not_reserved(to)?;
                if self.is_own(from, "staging") {
                    Ok(())
                } else {
                    Err(invalid(
                        "l'apply deve partire dalla propria staging/",
                        Some(seq),
                    ))
                }
            }
            JournalOpKind::Write { path, .. } => ensure_not_reserved(path),
            JournalOpKind::Delete { .. } => Err(not_allowed(seq)),
        }
    }

    fn check_purge_shape(&self, op: &JournalOpKind, seq: u64) -> Result<(), DomainError> {
        match op {
            JournalOpKind::Delete { path } => {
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
            JournalOpKind::Move { .. }
            | JournalOpKind::CopyThenDelete { .. }
            | JournalOpKind::Write { .. } => Err(not_allowed(seq)),
        }
    }

    fn check_cleanup_shape(&self, op: &JournalOpKind, seq: u64) -> Result<(), DomainError> {
        match op {
            JournalOpKind::Delete { path } => {
                if self.is_own(path, "staging") || self.is_own(path, "tmp") {
                    Ok(())
                } else {
                    Err(invalid(
                        "il cleanup riguarda solo staging/ e tmp/",
                        Some(seq),
                    ))
                }
            }
            JournalOpKind::Move { .. }
            | JournalOpKind::CopyThenDelete { .. }
            | JournalOpKind::Write { .. } => Err(not_allowed(seq)),
        }
    }

    /// Un percorso sovrascritto dall'apply è coperto se almeno uno snapshot coprente lo è.
    /// Con `must_be_done` lo snapshot deve essere completato; altrimenti basta che non sia
    /// annullato (registrazione dell'intent).
    fn ensure_covered(
        &self,
        path: &RelPath,
        seq: Option<u64>,
        must_be_done: bool,
    ) -> Result<(), DomainError> {
        let covered = self.ops.iter().any(|o| {
            o.phase() == Phase::Snapshot
                && is_usable_snapshot(o, must_be_done)
                && o.op()
                    .source()
                    .is_some_and(|src| path.is_same_or_under(src, PathCase::Insensitive))
        });
        if covered {
            Ok(())
        } else {
            Err(DomainError::UnprotectedOp {
                path: path.clone(),
                seq,
            })
        }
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
        if status == OpStatus::Done && overwrites(op.phase(), op.pre()) {
            self.ensure_covered(op.op().destination(), seq, true)?;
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

    /// Un errore può riferirsi solo a un'operazione presente e a uno stato già attraversato.
    fn check_error_record(&self, record: &TxnErrorRecord) -> Result<(), DomainError> {
        let missing_op = record
            .op_seq()
            .filter(|seq| !self.ops.iter().any(|o| o.seq() == *seq));
        if let Some(seq) = missing_op {
            return Err(invalid("errore su operazione inesistente", Some(seq)));
        }
        if !self
            .state_history
            .iter()
            .any(|c| c.state() == record.state())
        {
            return Err(invalid(
                "errore in uno stato mai attraversato",
                record.op_seq(),
            ));
        }
        Ok(())
    }

    /// Verifica completa, usata dopo la deserializzazione.
    fn validate(&self) -> Result<(), DomainError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(invalid("schema_version non supportata", None));
        }
        self.check_history()?;
        self.check_ops()?;
        if let Some(path) = &self.baseline {
            self.check_baseline(path)?;
        }
        check_previous_snapshot(self.txn_id, self.previous_snapshot)?;
        for record in &self.errors {
            self.check_error_record(record)?;
        }
        Ok(())
    }

    /// Cronologia: parte da `Created`, finisce nello stato attuale, ogni passo è una transizione
    /// della macchina a stati e gli istanti non decrescono né precedono la creazione.
    fn check_history(&self) -> Result<(), DomainError> {
        let first = self
            .state_history
            .first()
            .ok_or_else(|| invalid("cronologia degli stati vuota", None))?;
        if first.state() != TxnState::Created {
            return Err(invalid("la cronologia deve iniziare da Created", None));
        }
        if self.state_history.iter().any(|c| c.at() < self.created_at) {
            return Err(invalid("timestamp anteriore alla creazione", None));
        }
        if self.state_history.last().map(StateChange::state) != Some(self.state) {
            return Err(invalid("cronologia degli stati incoerente", None));
        }
        for pair in self.state_history.windows(2) {
            if let [prev, next] = pair {
                check_history_step(prev, next)?;
            }
        }
        Ok(())
    }

    fn check_ops(&self) -> Result<(), DomainError> {
        for (index, op) in self.ops.iter().enumerate() {
            if expected_seq(index) != Some(op.seq()) {
                return Err(invalid(
                    "numeri di sequenza non consecutivi",
                    Some(op.seq()),
                ));
            }
            self.check_op_shape(op.phase(), op.op(), op.seq())?;
            self.validate_op_against_state(op)?;
        }
        Ok(())
    }

    /// Le operazioni sull'istanza sono ammesse solo negli stati che ne consentono l'esito.
    fn instance_op_allowed(&self, status: OpStatus) -> bool {
        match self.state {
            TxnState::Created | TxnState::Preparing | TxnState::Prepared | TxnState::Failed => {
                false
            }
            TxnState::Committed => status == OpStatus::Done,
            TxnState::RolledBack => status == OpStatus::Undone,
            TxnState::Applying => status != OpStatus::Undone,
            TxnState::RollingBack => true,
        }
    }

    /// In lettura il purge richiede la conferma (U5): snapshot precedente in `PurgePending`
    /// (in corso) oppure `Purged` (completato). `Retained` non ammette cancellazioni.
    fn check_purge_confirmed(&self, seq: Option<u64>) -> Result<(), DomainError> {
        let confirmed = self.previous_snapshot.is_some_and(|p| {
            matches!(
                p.status(),
                SnapshotStatus::PurgePending | SnapshotStatus::Purged
            )
        });
        if confirmed {
            Ok(())
        } else {
            Err(invalid(
                "purge senza conferma dello snapshot precedente",
                seq,
            ))
        }
    }

    fn validate_op_against_state(&self, op: &JournalOp) -> Result<(), DomainError> {
        let seq = Some(op.seq());
        if op.phase().touches_instance() {
            if !self.instance_op_allowed(op.status()) {
                return Err(invalid(
                    "operazione sull'istanza incoerente con lo stato",
                    seq,
                ));
            }
        } else if !self.state.is_terminal()
            || (op.phase() == Phase::Purge && self.state != TxnState::Committed)
        {
            return Err(invalid(
                "cancellazione definitiva fuori da uno stato terminale",
                seq,
            ));
        }
        if op.phase() == Phase::Purge {
            self.check_purge_confirmed(seq)?;
        }
        if op.status() == OpStatus::Done && overwrites(op.phase(), op.pre()) {
            self.ensure_covered(op.op().destination(), seq, true)?;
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
