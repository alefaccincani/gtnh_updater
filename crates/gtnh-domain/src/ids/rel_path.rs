//! Percorso relativo alla radice di un'istanza, valido su Windows, Linux e macOS.

use crate::error::{RelPathIssue, ValidationError};

/// Directory del tool dentro la radice dell'istanza: mai toccata da snapshot o apply (M2-A).
pub const RESERVED_TOOL_DIR: &str = ".gtnh-updater";

/// Sensibilità alle maiuscole nei confronti tra percorsi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathCase {
    Sensitive,
    /// Per filesystem case-insensitive (Windows, macOS di default). Confronto ASCII.
    Insensitive,
}

/// Percorso relativo in forma canonica, con `/` come separatore.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct RelPath(String);

impl RelPath {
    /// Valida `input`: le stesse regole su tutte le piattaforme.
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        validate_rel_path(input).map_err(|issue| ValidationError::RelPath {
            input: input.to_owned(),
            issue,
        })?;
        Ok(Self(input.to_owned()))
    }

    /// Costruisce da una stringa già nota come valida (uso interno: UUID, `FileName`).
    pub(crate) fn from_trusted(path: String) -> Self {
        debug_assert!(
            validate_rel_path(&path).is_ok(),
            "percorso interno non valido"
        );
        Self(path)
    }

    /// Costruisce da un segmento già validato (uso interno: `FileName`).
    pub(crate) fn from_valid_segment(segment: String) -> Self {
        Self(segment)
    }

    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    /// Concatena due percorsi validi: il risultato è valido per costruzione.
    pub fn join(&self, other: &RelPath) -> RelPath {
        RelPath(format!("{}/{}", self.0, other.0))
    }

    pub fn parent(&self) -> Option<RelPath> {
        self.0
            .rsplit_once('/')
            .map(|(parent, _)| RelPath(parent.to_owned()))
    }

    /// Vero se `self` coincide con `ancestor` o sta sotto di esso, segmento per segmento.
    pub fn is_same_or_under(&self, ancestor: &RelPath, case: PathCase) -> bool {
        let mut own = self.segments();
        ancestor
            .segments()
            .all(|a| own.next().is_some_and(|s| segment_eq(s, a, case)))
    }

    /// Vero se il percorso è la directory del tool o sta sotto di essa (sempre case-insensitive).
    pub fn is_reserved(&self) -> bool {
        self.segments()
            .next()
            .is_some_and(|first| first.eq_ignore_ascii_case(RESERVED_TOOL_DIR))
    }
}

string_newtype!(RelPath);

fn segment_eq(a: &str, b: &str, case: PathCase) -> bool {
    match case {
        PathCase::Sensitive => a == b,
        PathCase::Insensitive => a.eq_ignore_ascii_case(b),
    }
}

pub(crate) fn validate_rel_path(input: &str) -> Result<(), RelPathIssue> {
    if input.is_empty() {
        return Err(RelPathIssue::Empty);
    }
    if input.starts_with('/') {
        return Err(RelPathIssue::Absolute);
    }
    input.split('/').try_for_each(validate_segment)
}

/// Caratteri vietati in un nome file su almeno una piattaforma ufficiale.
const FORBIDDEN_CHARS: &[char] = &['\\', ':', '<', '>', '"', '|', '?', '*'];

/// Nomi riservati da Windows, indipendentemente dall'estensione.
const RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub(crate) fn validate_segment(segment: &str) -> Result<(), RelPathIssue> {
    if segment.is_empty() {
        return Err(RelPathIssue::EmptySegment);
    }
    if segment == "." || segment == ".." {
        return Err(RelPathIssue::DotSegment);
    }
    if segment
        .chars()
        .any(|c| c.is_control() || FORBIDDEN_CHARS.contains(&c))
    {
        return Err(RelPathIssue::InvalidChar);
    }
    if segment.ends_with('.') || segment.ends_with(' ') {
        return Err(RelPathIssue::TrailingDotOrSpace);
    }
    let stem = segment.split('.').next().unwrap_or(segment);
    if RESERVED_NAMES.iter().any(|r| stem.eq_ignore_ascii_case(r)) {
        return Err(RelPathIssue::ReservedName);
    }
    Ok(())
}
