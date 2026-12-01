//! Copertura degli apply che sovrascrivono un percorso occupato. Una sola regola, usata dai
//! mutatori (`push_op`, `mark`) e dalla lettura (`validate`), così che ciò che un mutatore rifiuta
//! sia rifiutato anche in lettura:
//!
//! - apply `Intent`: serve uno snapshot coprente non annullato (F1);
//! - apply `Done`: serve uno snapshot coprente `Done`;
//! - apply `Undone`: nessun requisito.
//!
//! Annullare uno snapshot non può lasciare senza copertura un apply che sovrascrive e non è
//! annullato (F2): il rollback procede in ordine inverso, quindi l'apply va annullato per primo.

use crate::error::{DomainError, JournalReason};
use crate::ids::{PathCase, RelPath};
use crate::txn::{JournalOp, Observed, OpStatus, Phase, PreState};

/// Un apply che sovrascrive un percorso occupato (destinazione non assente).
pub(super) fn overwrites(phase: Phase, pre: PreState) -> bool {
    phase == Phase::Apply && pre.to() != Observed::Absent
}

/// Lo snapshot può coprire un percorso: non annullato, e completato se `must_be_done`.
fn is_usable_snapshot(op: &JournalOp, must_be_done: bool) -> bool {
    match (must_be_done, op.status()) {
        (true, OpStatus::Done) | (false, OpStatus::Intent | OpStatus::Done) => true,
        (true, OpStatus::Intent | OpStatus::Undone) | (false, OpStatus::Undone) => false,
    }
}

/// Un percorso è coperto se almeno uno snapshot coprente e utilizzabile lo contiene.
pub(super) fn ensure_covered(
    ops: &[JournalOp],
    path: &RelPath,
    seq: Option<u64>,
    must_be_done: bool,
) -> Result<(), DomainError> {
    let covered = ops.iter().any(|o| {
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

/// Regola di copertura per un apply che sovrascrive, secondo lo stato dell'operazione (F1).
pub(super) fn check_overwrite_coverage(
    ops: &[JournalOp],
    op: &JournalOp,
) -> Result<(), DomainError> {
    if !overwrites(op.phase(), op.pre()) {
        return Ok(());
    }
    let must_be_done = match op.status() {
        OpStatus::Intent => false,
        OpStatus::Done => true,
        OpStatus::Undone => return Ok(()),
    };
    ensure_covered(ops, op.op().destination(), Some(op.seq()), must_be_done)
}

/// Annullare lo snapshot `seq` è ammesso solo se nessun apply che sovrascrive, non annullato,
/// perde la copertura richiesta dal proprio stato (F2). Si verifica sullo stato risultante.
pub(super) fn check_snapshot_undo(ops: &[JournalOp], seq: u64) -> Result<(), DomainError> {
    let after: Vec<JournalOp> = ops
        .iter()
        .map(|o| {
            if o.seq() == seq {
                o.clone().with_status(OpStatus::Undone)
            } else {
                o.clone()
            }
        })
        .collect();
    for op in &after {
        if let Err(DomainError::UnprotectedOp { .. }) = check_overwrite_coverage(&after, op) {
            return Err(DomainError::InvalidJournal {
                reason: JournalReason::SnapshotUndoneBeforeDependentApply,
                seq: Some(seq),
            });
        }
    }
    Ok(())
}
