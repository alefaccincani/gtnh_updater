//! Identificatore di una mod: chiave di `github_mods` / `external_mods` nel manifest.

use crate::error::{ModIdReason, ValidationError};

const MAX_LEN: usize = 128;

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct ModId(String);

impl ModId {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        let reason = if input.trim().is_empty() {
            Some(ModIdReason::Empty)
        } else if input.len() > MAX_LEN {
            Some(ModIdReason::TooLong)
        } else if input == "." || input == ".." {
            Some(ModIdReason::SpecialSegment)
        } else if input
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
        {
            Some(ModIdReason::PathSeparatorOrControl)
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
