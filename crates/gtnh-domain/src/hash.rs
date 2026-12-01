//! Digest crittografici di lunghezza fissa, rappresentati come esadecimale minuscolo.

use crate::error::{HashReason, ValidationError};

macro_rules! digest_type {
    ($(#[$doc:meta])* $ty:ident, $len:expr, $algorithm:literal) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $ty([u8; $len]);

        impl $ty {
            pub const fn from_bytes(bytes: [u8; $len]) -> Self {
                Self(bytes)
            }

            /// Accetta esattamente la codifica esadecimale, maiuscola o minuscola, senza spazi.
            pub fn from_hex(input: &str) -> Result<Self, ValidationError> {
                if input.len() != $len * 2 {
                    return Err(ValidationError::Hash {
                        algorithm: $algorithm,
                        reason: HashReason::WrongLength,
                    });
                }
                let mut bytes = [0u8; $len];
                hex::decode_to_slice(input, &mut bytes).map_err(|_| ValidationError::Hash {
                    algorithm: $algorithm,
                    reason: HashReason::NotHex,
                })?;
                Ok(Self(bytes))
            }

            pub const fn as_bytes(&self) -> &[u8; $len] {
                &self.0
            }
        }

        impl std::fmt::Display for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&hex::encode(self.0))
            }
        }

        impl std::fmt::Debug for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}({self})", stringify!($ty))
            }
        }

        impl TryFrom<String> for $ty {
            type Error = ValidationError;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::from_hex(&value)
            }
        }

        impl From<$ty> for String {
            fn from(value: $ty) -> Self {
                value.to_string()
            }
        }
    };
}

digest_type!(
    /// SHA-256: pack ZIP (sidecar `.sha256`), manifest dei file copiati nel journal.
    Sha256, 32, "sha256"
);
digest_type!(
    /// SHA-1: Maven pubblica solo `.sha1` per i JAR delle mod.
    Sha1, 20, "sha1"
);
