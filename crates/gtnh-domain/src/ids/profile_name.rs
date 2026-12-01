//! Nome di un profilo: diventa parte di un nome file, quindi è ristretto all'ASCII sicuro.

use crate::error::{ProfileNameReason, ValidationError};

const MAX_LEN: usize = 64;

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct ProfileName(String);

impl ProfileName {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        let reason = if input.is_empty() || input.len() > MAX_LEN {
            Some(ProfileNameReason::LengthOutOfRange)
        } else if input.starts_with(' ') || input.ends_with(' ') {
            Some(ProfileNameReason::EdgeSpace)
        } else if !input
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-'))
        {
            Some(ProfileNameReason::DisallowedChars)
        } else {
            None
        };
        match reason {
            Some(reason) => Err(ValidationError::ProfileName {
                input: input.to_owned(),
                reason,
            }),
            None => Ok(Self(input.to_owned())),
        }
    }
}

string_newtype!(ProfileName);
