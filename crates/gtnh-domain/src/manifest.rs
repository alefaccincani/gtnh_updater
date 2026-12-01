//! Manifest nightly DAXXL e confronto con le mod installate.

use crate::channel::NightlyChannel;
use crate::error::{ManifestReason, ValidationError};
use crate::ids::{FileName, ModId};
use crate::instance::Target;
use crate::mod_info::ModMetadata;
use crate::time::Timestamp;
use crate::version::NightlyTag;
use std::collections::{BTreeMap, BTreeSet};

/// Invarianti: un solo record per `ModId`; il canale è nightly per costruzione.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "ManifestRepr", into = "ManifestRepr")]
pub struct ModManifest {
    channel: NightlyChannel,
    config_tag: NightlyTag,
    last_updated: Option<Timestamp>,
    mods: BTreeMap<ModId, ModMetadata>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ManifestRepr {
    channel: NightlyChannel,
    config_tag: NightlyTag,
    last_updated: Option<Timestamp>,
    mods: Vec<ModMetadata>,
}

impl ModManifest {
    pub fn new(
        channel: NightlyChannel,
        config_tag: NightlyTag,
        last_updated: Option<Timestamp>,
        mods: Vec<ModMetadata>,
    ) -> Result<Self, ValidationError> {
        let mut by_id = BTreeMap::new();
        for m in mods {
            if by_id.insert(m.id().clone(), m).is_some() {
                return Err(ValidationError::Manifest {
                    reason: ManifestReason::DuplicateModId,
                });
            }
        }
        Ok(Self {
            channel,
            config_tag,
            last_updated,
            mods: by_id,
        })
    }

    #[must_use]
    pub fn channel(&self) -> NightlyChannel {
        self.channel
    }

    #[must_use]
    pub fn config_tag(&self) -> &NightlyTag {
        &self.config_tag
    }

    #[must_use]
    pub fn last_updated(&self) -> Option<Timestamp> {
        self.last_updated
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.mods.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mods.is_empty()
    }

    /// Mod da installare sul lato indicato, ordinate per id.
    pub fn for_target(&self, target: Target) -> impl Iterator<Item = &ModMetadata> {
        self.mods
            .values()
            .filter(move |m| m.side().applies_to(target))
    }
}

impl TryFrom<ManifestRepr> for ModManifest {
    type Error = ValidationError;
    fn try_from(r: ManifestRepr) -> Result<Self, Self::Error> {
        Self::new(r.channel, r.config_tag, r.last_updated, r.mods)
    }
}

impl From<ModManifest> for ManifestRepr {
    fn from(m: ModManifest) -> Self {
        Self {
            channel: m.channel,
            config_tag: m.config_tag,
            last_updated: m.last_updated,
            mods: m.mods.into_values().collect(),
        }
    }
}

/// Esito del confronto tra manifest e cartella `mods/` (per nome file esatto).
/// La distinzione aggiunta/aggiornata richiede `mod_basename` e arriva in M3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModDiff {
    to_download: Vec<ModMetadata>,
    unchanged: Vec<FileName>,
    to_remove: Vec<FileName>,
    custom_kept: Vec<FileName>,
}

impl ModDiff {
    #[must_use]
    pub fn to_download(&self) -> &[ModMetadata] {
        &self.to_download
    }

    #[must_use]
    pub fn unchanged(&self) -> &[FileName] {
        &self.unchanged
    }

    /// File installati non attesi dal manifest e non custom: vanno spostati nello snapshot.
    #[must_use]
    pub fn to_remove(&self) -> &[FileName] {
        &self.to_remove
    }

    #[must_use]
    pub fn custom_kept(&self) -> &[FileName] {
        &self.custom_kept
    }
}

/// Le mod custom non vengono mai rimosse né riscaricate, anche se il nome coincide.
pub fn diff(
    manifest: &ModManifest,
    target: Target,
    installed: &BTreeSet<FileName>,
    custom: &BTreeSet<FileName>,
) -> ModDiff {
    let expected: BTreeSet<&FileName> = manifest
        .for_target(target)
        .map(ModMetadata::expected_file_name)
        .collect();
    let to_download = manifest
        .for_target(target)
        .filter(|m| {
            let file = m.expected_file_name();
            !installed.contains(file) && !custom.contains(file)
        })
        .cloned()
        .collect();
    let (custom_kept, others): (Vec<&FileName>, Vec<&FileName>) =
        installed.iter().partition(|f| custom.contains(*f));
    let (unchanged, to_remove): (Vec<&FileName>, Vec<&FileName>) =
        others.into_iter().partition(|f| expected.contains(*f));
    ModDiff {
        to_download,
        unchanged: unchanged.into_iter().cloned().collect(),
        to_remove: to_remove.into_iter().cloned().collect(),
        custom_kept: custom_kept.into_iter().cloned().collect(),
    }
}
