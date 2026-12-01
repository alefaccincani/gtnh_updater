//! Profilo nuovo (M2-B, salvato in TOML dal core). D3: nessuna lettura della config legacy.

use crate::channel::Channel;
use crate::error::{ProfileReason, ValidationError};
use crate::ids::{FileName, ProfileName};
use crate::instance::Instance;
use crate::version::InstalledVersion;
use std::collections::BTreeSet;

/// Invariante: `custom_mods` e `override_mods` sono disgiunti.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "ProfileRepr", into = "ProfileRepr")]
pub struct Profile {
    name: ProfileName,
    instance: Instance,
    channel: Channel,
    custom_mods: BTreeSet<FileName>,
    override_mods: BTreeSet<FileName>,
    installed: Option<InstalledVersion>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ProfileRepr {
    name: ProfileName,
    instance: Instance,
    channel: Channel,
    custom_mods: BTreeSet<FileName>,
    override_mods: BTreeSet<FileName>,
    installed: Option<InstalledVersion>,
}

const OVERLAP: ValidationError = ValidationError::Profile {
    reason: ProfileReason::CustomAndOverride,
};

impl Profile {
    #[must_use]
    pub fn new(name: ProfileName, instance: Instance, channel: Channel) -> Self {
        Self {
            name,
            instance,
            channel,
            custom_mods: BTreeSet::new(),
            override_mods: BTreeSet::new(),
            installed: None,
        }
    }

    #[must_use]
    pub fn name(&self) -> &ProfileName {
        &self.name
    }

    #[must_use]
    pub fn instance(&self) -> &Instance {
        &self.instance
    }

    #[must_use]
    pub fn channel(&self) -> Channel {
        self.channel
    }

    #[must_use]
    pub fn custom_mods(&self) -> &BTreeSet<FileName> {
        &self.custom_mods
    }

    #[must_use]
    pub fn override_mods(&self) -> &BTreeSet<FileName> {
        &self.override_mods
    }

    #[must_use]
    pub fn installed(&self) -> Option<&InstalledVersion> {
        self.installed.as_ref()
    }

    #[must_use]
    pub fn with_channel(self, channel: Channel) -> Self {
        Self { channel, ..self }
    }

    #[must_use]
    pub fn with_installed(self, installed: InstalledVersion) -> Self {
        Self {
            installed: Some(installed),
            ..self
        }
    }

    /// Mod aggiunta dall'utente: va conservata a ogni update (D3: dichiarata nel wizard).
    pub fn declare_custom(self, mod_file: FileName) -> Result<Self, ValidationError> {
        if self.override_mods.contains(&mod_file) {
            return Err(OVERLAP);
        }
        let mut custom_mods = self.custom_mods.clone();
        custom_mods.insert(mod_file);
        Ok(Self {
            custom_mods,
            ..self
        })
    }

    /// Mod del pack che l'utente sostituisce con una propria versione (F20).
    pub fn declare_override(self, mod_file: FileName) -> Result<Self, ValidationError> {
        if self.custom_mods.contains(&mod_file) {
            return Err(OVERLAP);
        }
        let mut override_mods = self.override_mods.clone();
        override_mods.insert(mod_file);
        Ok(Self {
            override_mods,
            ..self
        })
    }
}

impl TryFrom<ProfileRepr> for Profile {
    type Error = ValidationError;
    fn try_from(r: ProfileRepr) -> Result<Self, Self::Error> {
        if !r.custom_mods.is_disjoint(&r.override_mods) {
            return Err(OVERLAP);
        }
        Ok(Self {
            name: r.name,
            instance: r.instance,
            channel: r.channel,
            custom_mods: r.custom_mods,
            override_mods: r.override_mods,
            installed: r.installed,
        })
    }
}

impl From<Profile> for ProfileRepr {
    fn from(p: Profile) -> Self {
        Self {
            name: p.name,
            instance: p.instance,
            channel: p.channel,
            custom_mods: p.custom_mods,
            override_mods: p.override_mods,
            installed: p.installed,
        }
    }
}
