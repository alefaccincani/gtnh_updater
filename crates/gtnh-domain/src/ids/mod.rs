//! Newtype validati per identificatori e percorsi.

/// Implementa `as_str`, `Display`, `TryFrom<String>` e `From<T> for String` per un newtype
/// su `String` che espone `parse(&str) -> Result<Self, ValidationError>`.
macro_rules! string_newtype {
    ($ty:ident) => {
        impl $ty {
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $ty {
            type Error = $crate::error::ValidationError;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(&value)
            }
        }

        impl From<$ty> for String {
            fn from(value: $ty) -> Self {
                value.0
            }
        }

        impl std::fmt::Display for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

mod file_name;
mod mod_id;
mod profile_name;
mod rel_path;
mod uuid_ids;

pub use file_name::FileName;
pub use mod_id::ModId;
pub use profile_name::ProfileName;
pub use rel_path::{PathCase, RESERVED_TOOL_DIR, RelPath};
pub use uuid_ids::{InstanceId, TxnId};
