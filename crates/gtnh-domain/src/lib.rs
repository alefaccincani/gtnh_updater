//! Tipi di dominio puri di GTNH Updater: nessun I/O, nessun runtime async.
//!
//! Ogni tipo valida i propri invarianti nel costruttore: un valore che esiste è valido.

pub mod channel;
pub mod error;
pub mod hash;
pub mod ids;
pub mod instance;
pub mod manifest;
pub mod mod_info;
pub mod plan;
pub mod profile;
pub mod result;
pub mod snapshot;
pub mod time;
pub mod txn;
pub mod version;

pub use error::{
    DomainError, ErrorRecordReason, HashReason, HistoryEntryReason, InstanceReason, JournalReason,
    ManifestReason, ModIdReason, ModMetadataReason, NightlyTagReason, PlanReason,
    ProfileNameReason, ProfileReason, ReleaseLabelReason, RootIdentityReason, UuidReason,
    ValidationError, VersionReason,
};
