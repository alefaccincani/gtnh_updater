//! Identificatore di una mod: chiave di `github_mods` / `external_mods` nel manifest.

use crate::error::ValidationError;

const MAX_LEN: usize = 128;

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct ModId(String);

impl ModId {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        let reason = if input.trim().is_empty() {
            Some("vuoto")
        } else if input.len() > MAX_LEN {
            Some("più di 128 byte")
        } else if input == "." || input == ".." {
            Some("segmento speciale")
        } else if input
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
        {
            Some("separatore di percorso o carattere di controllo")
        } else {
            None
        };
        match reason {
            Some(reason) => Err(ValidationError::ModId {
                input: input.to_owned(),
                reason,
            }),
            None => Ok(Self(input.to_owned())),
        }
    }
}

string_newtype!(ModId);
