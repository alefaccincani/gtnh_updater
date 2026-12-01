//! Versioni GTNH. Non sono SemVer: il suffisso RC compare in maiuscolo e minuscolo
//! (`2.9.0-RC-1`, `2.8.0-rc-2`, `2.5.0-RC1`) e il numero sta dentro l'identificatore,
//! quindi l'ordinamento è definito qui (design M2 §4.2).

use crate::channel::{Channel, NightlyChannel, ReleaseKind};
use crate::error::{NightlyTagReason, ReleaseLabelReason, ValidationError, VersionReason};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum PreKind {
    Beta,
    Rc,
}

/// Suffisso pre-release: `beta` < `rc`, poi numero (assente < presente).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct PreRelease {
    kind: PreKind,
    number: Option<u32>,
}

/// Versione di una release GTNH: `N.N.N` con suffisso opzionale `-beta[-]N` o `-rc[-]N`.
/// Uguaglianza e ordinamento ignorano la grafia del suffisso; `Display` restituisce la stringa originale.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GtnhVersion {
    major: u32,
    minor: u32,
    patch: u32,
    pre: Option<PreRelease>,
    raw: String,
}

impl GtnhVersion {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        let invalid = |reason| ValidationError::Version {
            input: input.to_owned(),
            reason,
        };
        let (core, suffix) = match input.split_once('-') {
            Some((core, suffix)) => (core, Some(suffix)),
            None => (input, None),
        };
        let mut numbers = core.split('.').map(parse_number);
        let (Some(Some(major)), Some(Some(minor)), Some(Some(patch)), None) = (
            numbers.next(),
            numbers.next(),
            numbers.next(),
            numbers.next(),
        ) else {
            return Err(invalid(VersionReason::NotThreeNumbers));
        };
        let pre = suffix
            .map(|s| parse_pre_release(s).ok_or_else(|| invalid(VersionReason::UnknownSuffix)))
            .transpose()?;
        Ok(Self {
            major,
            minor,
            patch,
            pre,
            raw: input.to_owned(),
        })
    }

    pub fn is_prerelease(&self) -> bool {
        self.pre.is_some()
    }

    fn is_rc(&self) -> bool {
        self.pre.is_some_and(|p| p.kind == PreKind::Rc)
    }

    fn key(&self) -> (u32, u32, u32, bool, Option<PreRelease>) {
        // Una versione senza suffisso viene dopo ogni pre-release dello stesso N.N.N.
        (
            self.major,
            self.minor,
            self.patch,
            self.pre.is_none(),
            self.pre,
        )
    }
}

fn parse_number(part: &str) -> Option<u32> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

fn parse_pre_release(suffix: &str) -> Option<PreRelease> {
    let lower = suffix.to_ascii_lowercase();
    let (kind, rest) = match lower.strip_prefix("beta") {
        Some(rest) => (PreKind::Beta, rest),
        None => (PreKind::Rc, lower.strip_prefix("rc")?),
    };
    let number = match rest {
        "" => None,
        _ => Some(parse_number(rest.strip_prefix('-').unwrap_or(rest))?),
    };
    Some(PreRelease { kind, number })
}

impl PartialEq for GtnhVersion {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for GtnhVersion {}

impl std::hash::Hash for GtnhVersion {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl PartialOrd for GtnhVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for GtnhVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

impl std::fmt::Display for GtnhVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.raw)
    }
}

impl TryFrom<String> for GtnhVersion {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<GtnhVersion> for String {
    fn from(value: GtnhVersion) -> Self {
        value.raw
    }
}

/// Etichetta della pagina version history: le RC sono etichettate "Beta".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseLabel {
    Stable,
    Beta,
}

impl ReleaseLabel {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        if input.eq_ignore_ascii_case("stable") {
            Ok(Self::Stable)
        } else if input.eq_ignore_ascii_case("beta") {
            Ok(Self::Beta)
        } else {
            Err(ValidationError::ReleaseLabel {
                input: input.to_owned(),
                reason: ReleaseLabelReason::UnknownLabel,
            })
        }
    }
}

/// Release disponibile: il tipo dipende dall'etichetta **e** dal suffisso
/// (`2.4.1` è "Beta release" pur senza suffisso).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "ReleaseEntryRepr", into = "ReleaseEntryRepr")]
pub struct ReleaseEntry {
    version: GtnhVersion,
    kind: ReleaseKind,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ReleaseEntryRepr {
    version: GtnhVersion,
    kind: ReleaseKind,
}

impl ReleaseEntry {
    pub fn new(version: GtnhVersion, label: ReleaseLabel) -> Result<Self, ValidationError> {
        let kind = match label {
            ReleaseLabel::Stable if version.is_prerelease() => {
                return Err(ValidationError::ReleaseLabel {
                    input: version.to_string(),
                    reason: ReleaseLabelReason::StableOnPrerelease,
                });
            }
            ReleaseLabel::Stable => ReleaseKind::Stable,
            ReleaseLabel::Beta if version.is_rc() => ReleaseKind::Rc,
            ReleaseLabel::Beta => ReleaseKind::Beta,
        };
        Ok(Self { version, kind })
    }

    pub fn version(&self) -> &GtnhVersion {
        &self.version
    }

    pub fn kind(&self) -> ReleaseKind {
        self.kind
    }
}

impl TryFrom<ReleaseEntryRepr> for ReleaseEntry {
    type Error = ValidationError;
    fn try_from(repr: ReleaseEntryRepr) -> Result<Self, Self::Error> {
        let label = match repr.kind {
            ReleaseKind::Stable => ReleaseLabel::Stable,
            ReleaseKind::Beta | ReleaseKind::Rc => ReleaseLabel::Beta,
        };
        let entry = Self::new(repr.version, label)?;
        if entry.kind != repr.kind {
            return Err(ValidationError::ReleaseLabel {
                input: entry.version.to_string(),
                reason: ReleaseLabelReason::KindMismatch,
            });
        }
        Ok(entry)
    }
}

impl From<ReleaseEntry> for ReleaseEntryRepr {
    fn from(value: ReleaseEntry) -> Self {
        Self {
            version: value.version,
            kind: value.kind,
        }
    }
}

/// Config tag di un manifest nightly, es. `2.9.0-nightly-2026-05-11`.
/// Formato provvisorio: l'unico verificato nel sorgente originale (da confermare in M3).
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct NightlyTag {
    date: (u16, u8, u8),
    base: GtnhVersion,
    raw: String,
}

const NIGHTLY_MARKER: &str = "-nightly-";

impl NightlyTag {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        let invalid = |reason| ValidationError::NightlyTag {
            input: input.to_owned(),
            reason,
        };
        let (base, date) = input
            .split_once(NIGHTLY_MARKER)
            .ok_or_else(|| invalid(NightlyTagReason::MissingMarker))?;
        let base =
            GtnhVersion::parse(base).map_err(|_| invalid(NightlyTagReason::BaseVersionInvalid))?;
        if base.is_prerelease() {
            return Err(invalid(NightlyTagReason::BaseHasPrerelease));
        }
        let date = parse_date(date).ok_or_else(|| invalid(NightlyTagReason::DateFormat))?;
        Ok(Self {
            date,
            base,
            raw: input.to_owned(),
        })
    }

    pub fn base(&self) -> &GtnhVersion {
        &self.base
    }

    /// `(anno, mese, giorno)`.
    pub fn date(&self) -> (u16, u8, u8) {
        self.date
    }
}

fn parse_date(input: &str) -> Option<(u16, u8, u8)> {
    let parts: Vec<&str> = input.split('-').collect();
    let [year, month, day] = parts.as_slice() else {
        return None;
    };
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    let year = u16::try_from(parse_number(year)?).ok()?;
    let month = u8::try_from(parse_number(month)?).ok()?;
    let day = u8::try_from(parse_number(day)?).ok()?;
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((year, month, day))
}

impl std::fmt::Display for NightlyTag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.raw)
    }
}

impl TryFrom<String> for NightlyTag {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<NightlyTag> for String {
    fn from(value: NightlyTag) -> Self {
        value.raw
    }
}

/// Versione installata in un'istanza.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InstalledVersion {
    Release(ReleaseEntry),
    Nightly {
        channel: NightlyChannel,
        tag: NightlyTag,
    },
}

impl InstalledVersion {
    pub fn channel(&self) -> Channel {
        match self {
            Self::Release(_) => Channel::Release,
            Self::Nightly { channel, .. } => Channel::from(*channel),
        }
    }
}
