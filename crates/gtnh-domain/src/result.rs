//! Esito di un aggiornamento e voce della cronologia (nuova, JSON; D3: nessun import legacy).

use crate::channel::Channel;
use crate::error::ValidationError;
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
    #[must_use]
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

    #[must_use]
    pub fn txn_id(&self) -> TxnId {
        self.txn_id
    }

    #[must_use]
    pub fn outcome(&self) -> UpdateOutcome {
        self.outcome
    }

    #[must_use]
    pub fn warnings(&self) -> &[PlanWarning] {
        &self.warnings
    }
}

/// Invarianti in lettura: `channel` è quello della versione di arrivo; `unverified` è coerente
/// con `warnings` (stessa regola di [`HistoryEntry::from_result`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "HistoryEntryRepr", into = "HistoryEntryRepr")]
pub struct HistoryEntry {
    at: Timestamp,
    profile: ProfileName,
    txn_id: TxnId,
    from: Option<InstalledVersion>,
    to: InstalledVersion,
    channel: Channel,
    outcome: UpdateOutcome,
    unverified: bool,
    warnings: Vec<PlanWarning>,
    summary: String,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct HistoryEntryRepr {
    at: Timestamp,
    profile: ProfileName,
    txn_id: TxnId,
    from: Option<InstalledVersion>,
    to: InstalledVersion,
    channel: Channel,
    outcome: UpdateOutcome,
    unverified: bool,
    warnings: Vec<PlanWarning>,
    summary: String,
}

impl TryFrom<HistoryEntryRepr> for HistoryEntry {
    type Error = ValidationError;
    fn try_from(r: HistoryEntryRepr) -> Result<Self, Self::Error> {
        if r.channel != r.to.channel() {
            return Err(ValidationError::HistoryEntry {
                reason: "canale diverso da quello della versione di arrivo",
            });
        }
        if r.unverified != r.warnings.iter().any(PlanWarning::is_unverified) {
            return Err(ValidationError::HistoryEntry {
                reason: "flag unverified incoerente con gli avvisi",
            });
        }
        Ok(Self {
            at: r.at,
            profile: r.profile,
            txn_id: r.txn_id,
            from: r.from,
            to: r.to,
            channel: r.channel,
            outcome: r.outcome,
            unverified: r.unverified,
            warnings: r.warnings,
            summary: r.summary,
        })
    }
}

impl From<HistoryEntry> for HistoryEntryRepr {
    fn from(e: HistoryEntry) -> Self {
        Self {
            at: e.at,
            profile: e.profile,
            txn_id: e.txn_id,
            from: e.from,
            to: e.to,
            channel: e.channel,
            outcome: e.outcome,
            unverified: e.unverified,
            warnings: e.warnings,
            summary: e.summary,
        }
    }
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
            warnings: result.warnings.clone(),
            summary,
        }
    }

    #[must_use]
    pub fn channel(&self) -> Channel {
        self.channel
    }

    #[must_use]
    pub fn outcome(&self) -> UpdateOutcome {
        self.outcome
    }

    #[must_use]
    pub fn unverified(&self) -> bool {
        self.unverified
    }

    pub fn warnings(&self) -> &[PlanWarning] {
        &self.warnings
    }
}
