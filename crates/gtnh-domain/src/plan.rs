//! Piano di aggiornamento e approvazione. L'apply accetta solo un [`ApprovedPlan`].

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
    pub fn path(&self) -> &RelPath {
        match self {
            Self::Add(p) | Self::Replace(p) | Self::Remove(p) => p,
        }
    }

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
    /// D4: pack ZIP senza sidecar `.sha256`, installato con avviso.
    UnverifiedPack { artifact: FileName },
    /// U2: richiede conferma.
    UnverifiedMavenArtifacts { mods: Vec<ModId> },
    /// U5: il purge richiede conferma; senza conferma lo snapshot resta.
    PreviousSnapshotHasForeignFiles { files: Vec<RelPath> },
}

impl PlanWarning {
    pub fn confirmation(&self) -> Option<ConfirmationKind> {
        match self {
            Self::Downgrade | Self::UnverifiedPack { .. } => None,
            Self::UnverifiedMavenArtifacts { .. } => Some(ConfirmationKind::UnverifiedArtifacts),
            Self::PreviousSnapshotHasForeignFiles { .. } => {
                Some(ConfirmationKind::PurgeForeignSnapshot)
            }
        }
    }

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
        let warnings = with_downgrade(warnings, from.as_ref(), &to);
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

    pub fn target(&self) -> Target {
        self.target
    }

    pub fn from(&self) -> Option<&InstalledVersion> {
        self.from.as_ref()
    }

    pub fn to(&self) -> &InstalledVersion {
        &self.to
    }

    pub fn ops(&self) -> &[PlannedOp] {
        &self.ops
    }

    pub fn snapshot_scope(&self) -> &BTreeSet<RelPath> {
        &self.snapshot_scope
    }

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

fn with_downgrade(
    warnings: Vec<PlanWarning>,
    from: Option<&InstalledVersion>,
    to: &InstalledVersion,
) -> Vec<PlanWarning> {
    let is_downgrade = match (from, to) {
        (Some(InstalledVersion::Release(a)), InstalledVersion::Release(b)) => {
            b.version() < a.version()
        }
        _ => false,
    };
    if is_downgrade && !warnings.contains(&PlanWarning::Downgrade) {
        warnings
            .into_iter()
            .chain(std::iter::once(PlanWarning::Downgrade))
            .collect()
    } else {
        warnings
    }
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
    pub fn new(source: ApprovalSource, acknowledged: BTreeSet<ConfirmationKind>) -> Self {
        Self {
            source,
            acknowledged,
        }
    }

    pub fn source(&self) -> ApprovalSource {
        self.source
    }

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
    pub fn plan(&self) -> &UpdatePlan {
        &self.plan
    }

    pub fn approval(&self) -> &Approval {
        &self.approval
    }

    /// Se falso, lo snapshot precedente resta `Retained` dopo il commit (U5).
    pub fn purge_previous_snapshot(&self) -> bool {
        self.purge_previous_snapshot
    }
}
