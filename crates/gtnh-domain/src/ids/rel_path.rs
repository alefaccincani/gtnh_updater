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
    if input.len() > MAX_PATH_BYTES {
        return Err(RelPathIssue::TooLong);
    }
    if input.starts_with('/') {
        return Err(RelPathIssue::Absolute);
    }
    input.split('/').try_for_each(validate_segment)
}

/// Caratteri vietati in un nome file su almeno una piattaforma ufficiale.
const FORBIDDEN_CHARS: &[char] = &['\\', ':', '<', '>', '"', '|', '?', '*'];

/// Nomi di dispositivo riservati da Windows, indipendentemente dall'estensione.
/// Fonte: Microsoft, "Naming Files, Paths, and Namespaces" (verificata il 2026-12-01). L'elenco
/// ufficiale comprende `COM1`–`COM9` e `LPT1`–`LPT9`, più gli apici `¹²³`. `COM0` non compare
/// nell'elenco, ma la stessa pagina dice che è un symlink al dispositivo `Serial0` nel namespace
/// `Global??`: lo rifiutiamo per prudenza. `LPT0` non è citato in alcun punto e resta valido.
const RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "COM0", "COM1", "COM2", "COM3", "COM4",
    "COM5", "COM6", "COM7", "COM8", "COM9", "COM¹", "COM²", "COM³", "LPT1", "LPT2", "LPT3", "LPT4",
    "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "LPT¹", "LPT²", "LPT³",
];

/// Limite di lunghezza di un segmento, in byte UTF-8.
const MAX_SEGMENT_BYTES: usize = 255;

/// Limite di lunghezza di un percorso intero, in byte UTF-8.
const MAX_PATH_BYTES: usize = 4096;

/// Limiti di caratteri per la forma 8.3: nome base e estensione.
const SHORT_BASE_MAX_CHARS: usize = 8;
const SHORT_EXT_MAX_CHARS: usize = 3;

/// Valida un segmento: nessun separatore, nessun carattere vietato, nessun nome riservato,
/// nessuna forma 8.3 con tilde e lunghezza entro [`MAX_SEGMENT_BYTES`].
pub(crate) fn validate_segment(segment: &str) -> Result<(), RelPathIssue> {
    if segment.is_empty() {
        return Err(RelPathIssue::EmptySegment);
    }
    if segment.len() > MAX_SEGMENT_BYTES {
        return Err(RelPathIssue::TooLong);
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
    if is_reserved_device_name(segment) {
        return Err(RelPathIssue::ReservedName);
    }
    if is_short_name(segment) {
        return Err(RelPathIssue::ShortName);
    }
    Ok(())
}

/// Vero se lo stem (prima del primo punto, senza spazi finali) è un nome di dispositivo riservato.
/// Windows ignora gli spazi finali prima del punto: `CON .txt` è `CON`.
fn is_reserved_device_name(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .trim_end_matches(' ');
    RESERVED_NAMES.iter().any(|r| stem.eq_ignore_ascii_case(r))
}

/// Vero se il segmento è in forma 8.3 con tilde, come i nomi corti generati da Windows.
///
/// Regola: il nome base (prima del primo punto) ha al più 8 caratteri e termina con `~`
/// seguito da una o più cifre ASCII; l'estensione (tutto ciò che segue il primo punto),
/// se presente, ha al più 3 caratteri. Esempi: `GTNH-U~1`, `gt1f2a~1`, `ABC~12.TXT`, `a~1.jar`.
/// Non sono in forma 8.3: `abc~x`, `a~`, `~`, `a~1x`, `file~1~name.jar` (base di 11 caratteri).
fn is_short_name(segment: &str) -> bool {
    let (base, ext) = segment.split_once('.').unwrap_or((segment, ""));
    base.chars().count() <= SHORT_BASE_MAX_CHARS
        && ext.chars().count() <= SHORT_EXT_MAX_CHARS
        && ends_with_tilde_digits(base)
}

/// Vero se `base` termina con `~` seguito da almeno una cifra ASCII.
fn ends_with_tilde_digits(base: &str) -> bool {
    let without_digits = base.trim_end_matches(|c: char| c.is_ascii_digit());
    without_digits.len() < base.len() && without_digits.ends_with('~')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{FileName, TxnId};

    /// Le directory costruite da `txn_dir` (chiamante reale di `from_trusted`) superano la validazione completa.
    #[test]
    fn trusted_txn_dirs_pass_full_validation() {
        const SUB_DIRS: [&str; 4] = ["snapshot", "staging", "tmp", "baseline"];
        for bytes in [[1u8; 16], [0xab; 16], [0xff; 16]] {
            let id = TxnId::from_bytes(bytes).unwrap();
            let dir = crate::txn::txn_dir(id);
            assert!(validate_rel_path(dir.as_str()).is_ok(), "{dir}");
            for name in SUB_DIRS {
                let sub = RelPath::parse(name).unwrap();
                let path = dir.join(&sub);
                assert!(validate_rel_path(path.as_str()).is_ok(), "{path}");
            }
        }
    }

    /// I segmenti costruiti da `FileName` (chiamante reale di `from_valid_segment`) superano la validazione.
    #[test]
    fn trusted_file_name_segments_pass_full_validation() {
        for name in ["GT5-Unofficial-5.09.51.jar", "console.log", "a.jar", "x"] {
            let file = FileName::parse(name).unwrap();
            let rel: RelPath = file.into();
            assert!(validate_rel_path(rel.as_str()).is_ok(), "{rel}");
        }
    }
}
