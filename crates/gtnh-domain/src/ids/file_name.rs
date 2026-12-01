//! Nome di un singolo file (es. il JAR di una mod).

use super::RelPath;
use super::rel_path::validate_segment;
use crate::error::ValidationError;

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct FileName(String);

impl FileName {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        let issue = if input.contains('/') {
            Err(crate::error::RelPathIssue::InvalidChar)
        } else {
            validate_segment(input)
        };
        issue.map_err(|issue| ValidationError::FileName {
            input: input.to_owned(),
            issue,
        })?;
        Ok(Self(input.to_owned()))
    }
}

string_newtype!(FileName);

impl From<FileName> for RelPath {
    fn from(value: FileName) -> Self {
        RelPath::from_valid_segment(value.0)
    }
}
