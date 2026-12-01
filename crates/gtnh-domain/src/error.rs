//! Errori di validazione del dominio.

use thiserror::Error;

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
}

/// Errore prodotto da un costruttore validante del dominio.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ValidationError {
    #[error("percorso relativo non valido `{input}`: {issue:?}")]
    RelPath { input: String, issue: RelPathIssue },
    #[error("id di mod non valido `{input}`: {reason}")]
    ModId { input: String, reason: &'static str },
    #[error("nome file non valido `{input}`: {issue:?}")]
    FileName { input: String, issue: RelPathIssue },
    #[error("nome profilo non valido `{input}`: {reason}")]
    ProfileName { input: String, reason: &'static str },
    #[error("hash {algorithm} non valido: {reason}")]
    Hash {
        algorithm: &'static str,
        reason: &'static str,
    },
    #[error("UUID non valido `{input}`: {reason}")]
    Uuid { input: String, reason: &'static str },
    #[error("versione GTNH non valida `{input}`: {reason}")]
    Version { input: String, reason: &'static str },
    #[error("etichetta di release non valida `{input}`: {reason}")]
    ReleaseLabel { input: String, reason: &'static str },
    #[error("tag nightly non valido `{input}`: {reason}")]
    NightlyTag { input: String, reason: &'static str },
    #[error("il canale Release non è un canale nightly")]
    NotNightly,
    #[error("istanza non valida: {reason}")]
    Instance { reason: &'static str },
    #[error("profilo non valido: {reason}")]
    Profile { reason: &'static str },
    #[error("valore `side` sconosciuto `{input}`")]
    ModSide { input: String },
    #[error("metadati di mod non validi: {reason}")]
    ModMetadata { reason: &'static str },
    #[error("manifest non valido: {reason}")]
    Manifest { reason: &'static str },
}
