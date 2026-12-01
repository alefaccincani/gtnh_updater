//! Nome di un singolo file (es. il JAR di una mod).

use super::RelPath;
use super::rel_path::{RESERVED_TOOL_DIR, validate_segment};
use crate::error::{RelPathIssue, ValidationError};

#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(try_from = "String", into = "String")]
pub struct FileName(String);

impl FileName {
    pub fn parse(input: &str) -> Result<Self, ValidationError> {
        validate_file_name(input).map_err(|issue| ValidationError::FileName {
            input: input.to_owned(),
            issue,
        })?;
        Ok(Self(input.to_owned()))
    }
}

/// Un nome file è un solo segmento. `.gtnh-updater` è riservato anche come nome file
/// perché, convertito in `RelPath`, finirebbe alla radice dell'istanza (confronto case-insensitive).
fn validate_file_name(input: &str) -> Result<(), RelPathIssue> {
    if input.contains('/') {
        return Err(RelPathIssue::InvalidChar);
    }
    validate_segment(input)?;
    if input.eq_ignore_ascii_case(RESERVED_TOOL_DIR) {
        return Err(RelPathIssue::ReservedName);
    }
    Ok(())
}

string_newtype!(FileName);

impl From<FileName> for RelPath {
    fn from(value: FileName) -> Self {
        RelPath::from_valid_segment(value.0)
    }
}
