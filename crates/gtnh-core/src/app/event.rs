//! Eventi che il core invia all'interfaccia.

use super::command::PlanId;
use super::error::UserFacingError;
use gtnh_domain::ids::TxnId;
use gtnh_domain::plan::{ConfirmationKind, UpdatePlan};
use gtnh_domain::result::UpdateResult;
use gtnh_domain::txn::{TxnErrorRecord, TxnState};

/// Esito del confronto tra la radice registrata nel journal e quella trovata (U7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum IdentityCheck {
    Matches,
    /// Istanza spostata: UUID uguale, path canonico diverso.
    PathChanged,
    InstanceIdChanged,
    MarkerMissing,
}

impl IdentityCheck {
    /// U7: senza corrispondenza si può solo ispezionare, oppure riprendere con conferma.
    pub fn requires_confirmation(self) -> bool {
        self != Self::Matches
    }
}

/// Fasi della pipeline (ROADMAP M5), mostrate nella schermata di progresso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProgressPhase {
    Discovery,
    Download,
    Verification,
    Staging,
    Planning,
    Prepare,
    Snapshot,
    Apply,
    RestoreCustom,
    Patch,
    Verify,
    Commit,
    Rollback,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgressEvent {
    phase: ProgressPhase,
    done: u64,
    total: Option<u64>,
}

impl ProgressEvent {
    pub fn new(phase: ProgressPhase, done: u64, total: Option<u64>) -> Self {
        Self { phase, done, total }
    }

    pub fn phase(&self) -> ProgressPhase {
        self.phase
    }

    pub fn done(&self) -> u64 {
        self.done
    }

    pub fn total(&self) -> Option<u64> {
        self.total
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Event {
    /// All'avvio: transazione non conclusa trovata in una radice dei profili.
    PendingTransaction {
        txn_id: TxnId,
        state: TxnState,
        last_error: Option<TxnErrorRecord>,
        identity: IdentityCheck,
    },
    PlanReady {
        plan_id: PlanId,
        plan: UpdatePlan,
    },
    ApprovalRequired {
        plan_id: PlanId,
        needs: Vec<ConfirmationKind>,
    },
    Progress(ProgressEvent),
    Warning(String),
    Finished(UpdateResult),
    Failed(UserFacingError),
}
