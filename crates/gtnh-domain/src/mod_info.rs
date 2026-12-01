//! Metadati di una mod come li descrive il manifest DAXXL.

use crate::error::ValidationError;
use crate::ids::{FileName, ModId};
use crate::instance::Target;

/// Lato su cui la mod va installata. Valori visti nell'originale; un valore sconosciuto
/// è un errore esplicito (l'originale lo scartava in silenzio). Elenco completo da confermare in M3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum ModSide {
    Client,
    Server,
    Both,
    /// Come `Both` per l'originale; l'interazione con `PackFlavor` è da confermare in M3.
    BothJava9,
}

impl ModSide {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        match input.to_ascii_uppercase().as_str() {
            "CLIENT" => Ok(Self::Client),
            "SERVER" => Ok(Self::Server),
            "BOTH" => Ok(Self::Both),
            "BOTH_JAVA9" => Ok(Self::BothJava9),
            _ => Err(ValidationError::ModSide {
                input: input.to_owned(),
            }),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Client => "CLIENT",
            Self::Server => "SERVER",
            Self::Both => "BOTH",
            Self::BothJava9 => "BOTH_JAVA9",
        }
    }

    pub fn applies_to(self, target: Target) -> bool {
        match self {
            Self::Both | Self::BothJava9 => true,
            Self::Client => target == Target::Client,
            Self::Server => target == Target::Server,
        }
    }
}

impl TryFrom<String> for ModSide {
    type Error = ValidationError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<ModSide> for String {
    fn from(value: ModSide) -> Self {
        value.as_str().to_owned()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModSource {
    /// `github_mods`: JAR su Maven GTNH.
    GithubMaven,
    /// `external_mods` / `gtnh-assets.json`.
    External,
}

/// Invariante: `{id}-{version}.jar` è un [`FileName`] valido.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "ModMetadataRepr", into = "ModMetadataRepr")]
pub struct ModMetadata {
    id: ModId,
    version: String,
    side: ModSide,
    source: ModSource,
    file_name: FileName,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct ModMetadataRepr {
    id: ModId,
    version: String,
    side: ModSide,
    source: ModSource,
}

impl ModMetadata {
    pub fn new(
        id: ModId,
        version: &str,
        side: ModSide,
        source: ModSource,
    ) -> Result<Self, ValidationError> {
        if version.is_empty() || version.chars().any(char::is_whitespace) {
            return Err(ValidationError::ModMetadata {
                reason: "versione vuota o con spazi",
            });
        }
        let file_name = FileName::parse(&format!("{id}-{version}.jar")).map_err(|_| {
            ValidationError::ModMetadata {
                reason: "la versione produce un nome file non valido",
            }
        })?;
        Ok(Self {
            id,
            version: version.to_owned(),
            side,
            source,
            file_name,
        })
    }

    pub fn id(&self) -> &ModId {
        &self.id
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn side(&self) -> ModSide {
        self.side
    }

    pub fn source(&self) -> ModSource {
        self.source
    }

    /// Nome del JAR atteso nella cartella `mods/` (`Get-ExpectedModFileName`).
    pub fn expected_file_name(&self) -> FileName {
        self.file_name.clone()
    }
}

impl TryFrom<ModMetadataRepr> for ModMetadata {
    type Error = ValidationError;
    fn try_from(r: ModMetadataRepr) -> Result<Self, Self::Error> {
        Self::new(r.id, &r.version, r.side, r.source)
    }
}

impl From<ModMetadata> for ModMetadataRepr {
    fn from(m: ModMetadata) -> Self {
        Self {
            id: m.id,
            version: m.version,
            side: m.side,
            source: m.source,
        }
    }
}
