//! Operazioni registrate nel journal: Intent prima dell'esecuzione, Done dopo.

use crate::hash::Sha256;
use crate::ids::RelPath;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Sposta il contenuto dell'istanza nello snapshot della transazione.
    Snapshot,
    /// Porta il contenuto nuovo nell'istanza.
    Apply,
    /// Cancellazione definitiva dello snapshot precedente, solo dopo il commit.
    Purge,
    /// Rimozione di staging e file temporanei del tool (P-D1), in uno stato terminale.
    Cleanup,
}

impl Phase {
    pub fn touches_instance(self) -> bool {
        matches!(self, Self::Snapshot | Self::Apply)
    }
}

/// Voce del manifest di una copia cross-filesystem, verificata prima di cancellare la sorgente.
/// Tipi validati alla costruzione; nessuna invariante aggiuntiva da verificare nel journal.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ManifestEntry {
    path: RelPath,
    size: u64,
    sha256: Sha256,
}

impl ManifestEntry {
    pub fn new(path: RelPath, size: u64, sha256: Sha256) -> Self {
        Self { path, size, sha256 }
    }

    pub fn path(&self) -> &RelPath {
        &self.path
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn sha256(&self) -> Sha256 {
        self.sha256
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalOpKind {
    /// `rename` sullo stesso filesystem: `to` non deve esistere.
    Move { from: RelPath, to: RelPath },
    /// U6: fallback cross-filesystem, non atomico. `manifest` è scritto dopo la copia.
    CopyThenDelete {
        from: RelPath,
        to: RelPath,
        manifest: Option<Vec<ManifestEntry>>,
    },
    /// File nuovo scritto tramite tmp nella directory della transazione.
    Write { path: RelPath, sha256: Sha256 },
    /// Cancellazione definitiva: solo in Purge e Cleanup.
    Delete { path: RelPath },
}

impl JournalOpKind {
    /// Percorso che l'operazione crea o occupa.
    pub fn destination(&self) -> &RelPath {
        match self {
            Self::Move { to, .. } | Self::CopyThenDelete { to, .. } => to,
            Self::Write { path, .. } | Self::Delete { path } => path,
        }
    }

    pub fn source(&self) -> Option<&RelPath> {
        match self {
            Self::Move { from, .. } | Self::CopyThenDelete { from, .. } => Some(from),
            Self::Write { .. } | Self::Delete { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpStatus {
    Intent,
    Done,
    /// Definitivo: un'operazione annullata non torna mai Done.
    Undone,
}

/// Stato osservato di un percorso prima dell'Intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Observed {
    Absent,
    File { size: u64 },
    Dir,
}

/// Stato di sorgente e destinazione prima dell'Intent: distingue "mai eseguita" da "eseguita".
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PreState {
    from: Observed,
    to: Observed,
}

impl PreState {
    pub fn new(from: Observed, to: Observed) -> Self {
        Self { from, to }
    }

    pub fn from(&self) -> Observed {
        self.from
    }

    pub fn to(&self) -> Observed {
        self.to
    }
}

/// Operazione del journal. Le invarianti (fase, percorsi, stato e copertura dello snapshot)
/// dipendono dal contesto del journal e sono verificate da `Journal::validate`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JournalOp {
    seq: u64,
    phase: Phase,
    op: JournalOpKind,
    status: OpStatus,
    pre: PreState,
}

impl JournalOp {
    pub(crate) fn new(seq: u64, phase: Phase, op: JournalOpKind, pre: PreState) -> Self {
        Self {
            seq,
            phase,
            op,
            status: OpStatus::Intent,
            pre,
        }
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn op(&self) -> &JournalOpKind {
        &self.op
    }

    pub fn status(&self) -> OpStatus {
        self.status
    }

    pub fn pre(&self) -> PreState {
        self.pre
    }

    /// `rename` è atomico per singola operazione; `CopyThenDelete` no.
    pub fn is_atomic(&self) -> bool {
        !matches!(self.op, JournalOpKind::CopyThenDelete { .. })
    }

    pub(crate) fn with_status(self, status: OpStatus) -> Self {
        Self { status, ..self }
    }
}
