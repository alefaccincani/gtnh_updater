//! Comandi che l'interfaccia invia al core.

use gtnh_domain::channel::{Channel, NightlyChannel};
use gtnh_domain::ids::{FileName, ProfileName, TxnId};
use gtnh_domain::instance::Instance;
use gtnh_domain::plan::Approval;
use gtnh_domain::version::GtnhVersion;
use std::collections::BTreeSet;

/// Identificatore opaco di un piano proposto dal core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlanId(u64);

impl PlanId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }
}

/// Identificatore opaco di un'operazione in corso (per l'annullamento).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OpId(u64);

impl OpId {
    pub fn new(id: u64) -> Self {
        Self(id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionChoice {
    LatestStable,
    /// "Update to latest beta" dell'originale: l'ultima beta o RC.
    LatestPrerelease,
    Release(GtnhVersion),
    Nightly(NightlyChannel),
}

/// Profilo prodotto dal setup wizard (D3: le mod custom si dichiarano prima del primo update).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileDraft {
    pub name: ProfileName,
    pub instance: Instance,
    pub channel: Channel,
    pub custom_mods: BTreeSet<FileName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Command {
    Detect,
    LoadProfiles,
    SaveProfile(ProfileDraft),
    ListReleases,
    CheckNightly(NightlyChannel),
    PlanUpdate {
        profile: ProfileName,
        to: VersionChoice,
    },
    Approve {
        plan_id: PlanId,
        approval: Approval,
    },
    /// Prima di `Applying` porta a `Failed`; durante `Applying` avvia il rollback.
    Cancel {
        op_id: OpId,
    },
    /// U7: con identità diversa serve `confirm_identity_mismatch`.
    ResumeRollback {
        txn_id: TxnId,
        confirm_identity_mismatch: bool,
    },
    InspectTxn {
        txn_id: TxnId,
    },
    RevertLastUpdate {
        profile: ProfileName,
    },
}
