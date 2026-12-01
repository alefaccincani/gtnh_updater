//! Identificatori UUID (M2-A): istanza permanente e singola transazione.
//! La generazione (v4) avviene nel core: il dominio non usa fonti di casualità.

use crate::error::ValidationError;
use uuid::Uuid;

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
                    reason: "formato non riconosciuto",
                })?;
                Self::from_uuid(uuid, input)
            }

            /// Da 16 byte casuali generati dal core.
            pub fn from_bytes(bytes: [u8; 16]) -> Result<Self, ValidationError> {
                let uuid = Uuid::from_bytes(bytes);
                Self::from_uuid(uuid, &uuid.to_string())
            }

            fn from_uuid(uuid: Uuid, input: &str) -> Result<Self, ValidationError> {
                if uuid.is_nil() {
                    return Err(ValidationError::Uuid {
                        input: input.to_owned(),
                        reason: "UUID nullo",
                    });
                }
                Ok(Self(uuid))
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
