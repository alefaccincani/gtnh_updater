//! Errori del dominio: [`ValidationError`] per i costruttori dei valori,
//! [`DomainError`] per le regole tra più valori (piano, journal, transizioni).

use crate::ids::RelPath;
use crate::plan::ConfirmationKind;
use crate::txn::{TxnEvent, TxnState};
use thiserror::Error;

mod reason;

pub use reason::{
    ErrorRecordReason, HashReason, HistoryEntryReason, InstanceReason, JournalReason,
    ManifestReason, ModIdReason, ModMetadataReason, NightlyTagReason, PlanReason,
    ProfileNameReason, ProfileReason, ReleaseLabelReason, RootIdentityReason, UuidReason,
    VersionReason,
};

/// Motivo per cui una stringa non è un [`crate::ids::RelPath`] valido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelPathIssue {
    Empty,
    Absolute,
    EmptySegment,
    DotSegment,
    InvalidChar,
    ReservedName,
    TrailingDotOrSpace,
    /// Segmento in forma 8.3 con tilde (es. `GTNH-U~1`), risolvibile da Windows come nome corto.
    ShortName,
    /// Segmento oltre 255 byte UTF-8 o percorso oltre 4096 byte UTF-8.
    TooLong,
}

/// Errore prodotto da un costruttore validante del dominio.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    #[error("percorso relativo non valido `{input}`: {issue:?}")]
    RelPath { input: String, issue: RelPathIssue },
    #[error("id di mod non valido `{input}`: {reason}")]
    ModId { input: String, reason: ModIdReason },
    #[error("nome file non valido `{input}`: {issue:?}")]
    FileName { input: String, issue: RelPathIssue },
    #[error("nome profilo non valido `{input}`: {reason}")]
    ProfileName {
        input: String,
        reason: ProfileNameReason,
    },
    #[error("hash {algorithm} non valido: {reason}")]
    Hash {
        algorithm: &'static str,
        reason: HashReason,
    },
    #[error("UUID non valido `{input}`: {reason}")]
    Uuid { input: String, reason: UuidReason },
    #[error("versione GTNH non valida `{input}`: {reason}")]
    Version {
        input: String,
        reason: VersionReason,
    },
    #[error("etichetta di release non valida `{input}`: {reason}")]
    ReleaseLabel {
        input: String,
        reason: ReleaseLabelReason,
    },
    #[error("tag nightly non valido `{input}`: {reason}")]
    NightlyTag {
        input: String,
        reason: NightlyTagReason,
    },
    #[error("il canale Release non è un canale nightly")]
    NotNightly,
    #[error("istanza non valida: {reason}")]
    Instance { reason: InstanceReason },
    #[error("profilo non valido: {reason}")]
    Profile { reason: ProfileReason },
    #[error("valore `side` sconosciuto `{input}`")]
    ModSide { input: String },
    #[error("metadati di mod non validi: {reason}")]
    ModMetadata { reason: ModMetadataReason },
    #[error("voce di cronologia non valida: {reason}")]
    HistoryEntry { reason: HistoryEntryReason },
    #[error("manifest non valido: {reason}")]
    Manifest { reason: ManifestReason },
    #[error("record di errore non valido: {reason}")]
    ErrorRecord { reason: ErrorRecordReason },
    #[error("identità della radice non valida: {reason}")]
    RootIdentity { reason: RootIdentityReason },
}

/// Violazione di una regola che coinvolge più valori del dominio.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error(transparent)]
    Validation(#[from] ValidationError),
    #[error("operazione su `{path}` non protetta dallo snapshot (op {seq:?})")]
    UnprotectedOp { path: RelPath, seq: Option<u64> },
    #[error("`{path}` è nella directory riservata del tool")]
    ReservedPath { path: RelPath },
    #[error("piano non valido: {reason}")]
    InvalidPlan { reason: PlanReason },
    #[error("conferme mancanti: {missing:?}")]
    PlanNotApprovable { missing: Vec<ConfirmationKind> },
    #[error("transizione non ammessa: {from:?} + {event:?}")]
    InvalidTransition { from: TxnState, event: TxnEvent },
    #[error("journal non valido: {reason} (op {seq:?})")]
    InvalidJournal {
        reason: JournalReason,
        seq: Option<u64>,
    },
}
