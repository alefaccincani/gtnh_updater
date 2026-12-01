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
}
