//! Piano di aggiornamento e approvazione. L'apply accetta solo un [`ApprovedPlan`].

use crate::channel::Channel;
use crate::error::DomainError;
use crate::ids::{FileName, ModId, PathCase, RelPath};
use crate::instance::Target;
use crate::version::InstalledVersion;
use std::collections::BTreeSet;

/// Operazione dell'apply sull'istanza, relativa alla radice della transazione.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlannedOp {
    /// Percorso nuovo: non esiste prima dell'apply.
    Add(RelPath),
    /// Contenuto esistente sostituito: va prima nello snapshot.
    Replace(RelPath),
    /// Contenuto esistente rimosso, cioè spostato nello snapshot (M2-D).
    Remove(RelPath),
}

impl PlannedOp {
    #[must_use]
    pub fn path(&self) -> &RelPath {
        match self {
            Self::Add(p) | Self::Replace(p) | Self::Remove(p) => p,
        }
    }

    #[must_use]
    pub fn is_destructive(&self) -> bool {
        !matches!(self, Self::Add(_))
    }
}

/// Conferma esplicita che un avviso può richiedere.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmationKind {
    /// U2: JAR Maven senza `.sha1` (404).
    UnverifiedArtifacts,
    /// U5: purge di uno snapshot precedente che contiene file estranei al pack.
    PurgeForeignSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanWarning {
    /// F43: la versione di destinazione è precedente a quella installata.
    Downgrade,
    /// Cambio tra Release e Nightly: l'ordine tra le due famiglie non è definito, quindi non è un
    /// downgrade. Avviso senza conferma. Non emesso tra Daily ed Experimental.
    ChannelSwitch { from: Channel, to: Channel },
    /// D4: pack ZIP senza sidecar `.sha256`, installato con avviso.
    UnverifiedPack { artifact: FileName },
    /// U2: richiede conferma.
    UnverifiedMavenArtifacts { mods: Vec<ModId> },
    /// U5: il purge richiede conferma; senza conferma lo snapshot resta.
    PreviousSnapshotHasForeignFiles { files: Vec<RelPath> },
}

impl PlanWarning {
    #[must_use]
    pub fn confirmation(&self) -> Option<ConfirmationKind> {
        match self {
            Self::Downgrade | Self::ChannelSwitch { .. } | Self::UnverifiedPack { .. } => None,
            Self::UnverifiedMavenArtifacts { .. } => Some(ConfirmationKind::UnverifiedArtifacts),
            Self::PreviousSnapshotHasForeignFiles { .. } => {
                Some(ConfirmationKind::PurgeForeignSnapshot)
            }
        }
    }

    #[must_use]
    pub fn is_unverified(&self) -> bool {
        matches!(
            self,
            Self::UnverifiedPack { .. } | Self::UnverifiedMavenArtifacts { .. }
        )
    }
}

/// Invarianti: almeno un'operazione; ogni operazione distruttiva coperta da `snapshot_scope`
/// (confronto case-insensitive); nessun percorso sotto `.gtnh-updater`; versione di partenza
/// diversa da quella di arrivo salvo force clean sync (F37).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct UpdatePlan {
    target: Target,
    from: Option<InstalledVersion>,
    to: InstalledVersion,
    ops: Vec<PlannedOp>,
    snapshot_scope: BTreeSet<RelPath>,
    warnings: Vec<PlanWarning>,
    force_clean_sync: bool,
}

impl UpdatePlan {
    pub fn new(
        target: Target,
        from: Option<InstalledVersion>,
        to: InstalledVersion,
        ops: Vec<PlannedOp>,
        snapshot_scope: BTreeSet<RelPath>,
        warnings: Vec<PlanWarning>,
        force_clean_sync: bool,
    ) -> Result<Self, DomainError> {
        if ops.is_empty() {
            return Err(DomainError::InvalidPlan {
                reason: "nessuna operazione",
            });
        }
        if from.as_ref() == Some(&to) && !force_clean_sync {
            return Err(DomainError::InvalidPlan {
                reason: "versione già installata (serve il force clean sync)",
            });
        }
        let reserved = ops
            .iter()
            .map(PlannedOp::path)
            .chain(snapshot_scope.iter())
            .find(|p| p.is_reserved());
        if let Some(path) = reserved {
            return Err(DomainError::ReservedPath { path: path.clone() });
        }
        if let Some(op) = ops
            .iter()
            .find(|op| op.is_destructive() && !is_covered(op.path(), &snapshot_scope))
        {
            return Err(DomainError::UnprotectedOp {
                path: op.path().clone(),
                seq: None,
            });
        }
        let warnings = with_transition_warnings(warnings, from.as_ref(), &to);
        Ok(Self {
            target,
            from,
            to,
            ops,
            snapshot_scope,
            warnings,
            force_clean_sync,
        })
    }

    #[must_use]
    pub fn target(&self) -> Target {
        self.target
    }

    #[must_use]
    pub fn from(&self) -> Option<&InstalledVersion> {
        self.from.as_ref()
    }

    #[must_use]
    pub fn to(&self) -> &InstalledVersion {
        &self.to
    }

    #[must_use]
    pub fn ops(&self) -> &[PlannedOp] {
        &self.ops
    }

    #[must_use]
    pub fn snapshot_scope(&self) -> &BTreeSet<RelPath> {
        &self.snapshot_scope
    }

    #[must_use]
    pub fn warnings(&self) -> &[PlanWarning] {
        &self.warnings
    }

    /// Interattivo: serve la conferma degli artefatti non verificati; il purge senza conferma
    /// lascia lo snapshot (U5). Senza TTY (U8): ogni conferma richiesta deve arrivare da un flag.
    pub fn approve(self, approval: Approval) -> Result<ApprovedPlan, DomainError> {
        let missing: Vec<ConfirmationKind> = self
            .warnings
            .iter()
            .filter_map(PlanWarning::confirmation)
            .filter(|kind| !approval.acknowledged.contains(kind))
            .filter(|kind| {
                approval.source == ApprovalSource::CliFlags
                    || *kind != ConfirmationKind::PurgeForeignSnapshot
            })
            .collect();
        if !missing.is_empty() {
            return Err(DomainError::PlanNotApprovable { missing });
        }
        let has_foreign = self
            .warnings
            .iter()
            .any(|w| w.confirmation() == Some(ConfirmationKind::PurgeForeignSnapshot));
        let purge_previous_snapshot = !has_foreign
            || approval
                .acknowledged
                .contains(&ConfirmationKind::PurgeForeignSnapshot);
        Ok(ApprovedPlan {
            plan: self,
            approval,
            purge_previous_snapshot,
        })
    }
}

fn is_covered(path: &RelPath, scope: &BTreeSet<RelPath>) -> bool {
    scope
        .iter()
        .any(|s| path.is_same_or_under(s, PathCase::Insensitive))
}

/// Aggiunge gli avvisi di transizione di versione (downgrade, cambio di canale) senza duplicati.
fn with_transition_warnings(
    warnings: Vec<PlanWarning>,
    from: Option<&InstalledVersion>,
    to: &InstalledVersion,
) -> Vec<PlanWarning> {
    let transition = [
        is_downgrade(from, to).then_some(PlanWarning::Downgrade),
        channel_switch(from, to),
    ];
    transition
        .into_iter()
        .flatten()
        .fold(warnings, |mut acc, warning| {
            if !acc.contains(&warning) {
                acc.push(warning);
            }
            acc
        })
}

/// Release confrontate per versione; Nightly per data e base del tag (ordinamento derivato di
/// [`NightlyTag`], la grammatica del tag è provvisoria fino a M3). Release e Nightly non sono
/// confrontabili: nessun downgrade.
fn is_downgrade(from: Option<&InstalledVersion>, to: &InstalledVersion) -> bool {
    match (from, to) {
        (Some(InstalledVersion::Release(a)), InstalledVersion::Release(b)) => {
            b.version() < a.version()
        }
        (
            Some(InstalledVersion::Nightly { tag: a, .. }),
            InstalledVersion::Nightly { tag: b, .. },
        ) => b < a,
        (None, _)
        | (Some(InstalledVersion::Release(_)), InstalledVersion::Nightly { .. })
        | (Some(InstalledVersion::Nightly { .. }), InstalledVersion::Release(_)) => false,
    }
}

/// Solo Release↔Nightly: l'ordine tra le due famiglie non è definito. Daily↔Experimental non è
/// un cambio di canale avvisato: per quei passaggi conta solo l'ordine dei tag (Downgrade).
fn channel_switch(from: Option<&InstalledVersion>, to: &InstalledVersion) -> Option<PlanWarning> {
    let from = from?.channel();
    let to = to.channel();
    let switches = match (from, to) {
        (Channel::Release, Channel::Daily | Channel::Experimental)
        | (Channel::Daily | Channel::Experimental, Channel::Release) => true,
        (Channel::Release, Channel::Release)
        | (Channel::Daily | Channel::Experimental, Channel::Daily | Channel::Experimental) => false,
    };
    switches.then_some(PlanWarning::ChannelSwitch { from, to })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalSource {
    Interactive,
    /// U8: flag CLI espliciti, registrati nel log.
    CliFlags,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Approval {
    source: ApprovalSource,
    acknowledged: BTreeSet<ConfirmationKind>,
}

impl Approval {
    #[must_use]
    pub fn new(source: ApprovalSource, acknowledged: BTreeSet<ConfirmationKind>) -> Self {
        Self {
            source,
            acknowledged,
        }
    }

    #[must_use]
    pub fn source(&self) -> ApprovalSource {
        self.source
    }

    #[must_use]
    pub fn acknowledged(&self) -> &BTreeSet<ConfirmationKind> {
        &self.acknowledged
    }
}

/// Piano approvato: costruibile solo con [`UpdatePlan::approve`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ApprovedPlan {
    plan: UpdatePlan,
    approval: Approval,
    purge_previous_snapshot: bool,
}

impl ApprovedPlan {
    #[must_use]
    pub fn plan(&self) -> &UpdatePlan {
        &self.plan
    }

    #[must_use]
    pub fn approval(&self) -> &Approval {
        &self.approval
    }

    /// Se falso, lo snapshot precedente resta `Retained` dopo il commit (U5).
    #[must_use]
    pub fn purge_previous_snapshot(&self) -> bool {
        self.purge_previous_snapshot
    }
}
