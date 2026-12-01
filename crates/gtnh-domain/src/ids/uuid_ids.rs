//! Identificatori UUID (M2-A): istanza permanente e singola transazione.
//! La generazione (v4) avviene nel core: il dominio non usa fonti di casualità.

use crate::error::{UuidReason, ValidationError};
use uuid::Uuid;

/// Errore per un UUID nil; `input` è la forma con cui il valore è stato fornito.
fn nil_error(input: &str) -> ValidationError {
    ValidationError::Uuid {
        input: input.to_owned(),
        reason: UuidReason::Nil,
    }
}

macro_rules! uuid_id {
    ($(#[$doc:meta])* $ty:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $ty(Uuid);

        impl $ty {
            pub fn parse(input: &str) -> Result<Self, ValidationError> {
                let uuid = Uuid::try_parse(input).map_err(|_| ValidationError::Uuid {
                    input: input.to_owned(),
                    reason: UuidReason::UnrecognizedFormat,
                })?;
                Self::from_uuid(uuid).ok_or_else(|| nil_error(input))
            }

            /// Da 16 byte casuali generati dal core. La stringa dell'UUID serve solo per l'errore.
            pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, ValidationError> {
                let uuid = Uuid::from_bytes(bytes);
                Self::from_uuid(uuid).ok_or_else(|| nil_error(&uuid.to_string()))
            }

            fn from_uuid(uuid: Uuid) -> Option<Self> {
                (!uuid.is_nil()).then_some(Self(uuid))
            }
        }

        impl std::fmt::Display for $ty {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.hyphenated().fmt(f)
            }
        }

        impl TryFrom<String> for $ty {
            type Error = ValidationError;
            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::parse(&value)
            }
        }

        impl From<$ty> for String {
            fn from(value: $ty) -> Self {
                value.to_string()
            }
        }
    };
}

uuid_id!(
    /// UUID permanente dell'istanza, salvato nel marker `.gtnh-updater/instance.json`.
    InstanceId
);
uuid_id!(
    /// UUID distinto per ogni transazione: nome della directory `.gtnh-updater/txn/<id>/`.
    TxnId
);
