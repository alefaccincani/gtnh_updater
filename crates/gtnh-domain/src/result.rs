//! Esito di un aggiornamento e voce della cronologia (nuova, JSON; D3: nessun import legacy).

use crate::channel::Channel;
use crate::ids::{ProfileName, TxnId};
use crate::plan::PlanWarning;
use crate::time::Timestamp;
use crate::version::InstalledVersion;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateOutcome {
    Committed,
    RolledBack,
    /// Fallito prima dell'apply: istanza intatta (M2-D).
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateResult {
    txn_id: TxnId,
    outcome: UpdateOutcome,
    from: Option<InstalledVersion>,
    to: InstalledVersion,
    warnings: Vec<PlanWarning>,
}

impl UpdateResult {
    pub fn new(
        txn_id: TxnId,
        outcome: UpdateOutcome,
        from: Option<InstalledVersion>,
        to: InstalledVersion,
        warnings: Vec<PlanWarning>,
    ) -> Self {
        Self {
            txn_id,
            outcome,
            from,
            to,
            warnings,
        }
    }

    pub fn txn_id(&self) -> TxnId {
        self.txn_id
    }

    pub fn outcome(&self) -> UpdateOutcome {
        self.outcome
    }

    pub fn warnings(&self) -> &[PlanWarning] {
        &self.warnings
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HistoryEntry {
    at: Timestamp,
    profile: ProfileName,
    txn_id: TxnId,
    from: Option<InstalledVersion>,
    to: InstalledVersion,
    channel: Channel,
    outcome: UpdateOutcome,
    unverified: bool,
    summary: String,
}

impl HistoryEntry {
    pub fn from_result(
        at: Timestamp,
        profile: ProfileName,
        result: &UpdateResult,
        summary: String,
    ) -> Self {
        Self {
            at,
            profile,
            txn_id: result.txn_id,
            from: result.from.clone(),
            to: result.to.clone(),
            channel: result.to.channel(),
            outcome: result.outcome,
            unverified: result.warnings.iter().any(PlanWarning::is_unverified),
            summary,
        }
    }

    pub fn channel(&self) -> Channel {
        self.channel
    }

    pub fn outcome(&self) -> UpdateOutcome {
        self.outcome
    }

    pub fn unverified(&self) -> bool {
        self.unverified
    }
}
