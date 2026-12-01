//! API verso l'interfaccia utente: [`Command`] in ingresso, [`Event`] in uscita.
//! In M2 esistono solo i tipi; `Core` (avvio, lock, recovery, coda dei comandi) arriva in M3.

mod command;
pub mod error;
mod event;
mod options;

pub use command::{Command, OpId, PlanId, ProfileDraft, VersionChoice};
pub use event::{Event, IdentityCheck, ProgressEvent, ProgressPhase};
pub use options::StartOptions;

pub use gtnh_domain::channel::{Channel, NightlyChannel, ReleaseKind};
pub use gtnh_domain::ids::{FileName, InstanceId, ModId, ProfileName, RelPath, TxnId};
pub use gtnh_domain::instance::{
    ClientInstall, Instance, Launcher, PackFlavor, ServerHost, ServerInstall, Target,
};
pub use gtnh_domain::plan::{Approval, ApprovalSource, ConfirmationKind, PlanWarning, UpdatePlan};
pub use gtnh_domain::profile::Profile;
pub use gtnh_domain::result::{HistoryEntry, UpdateOutcome, UpdateResult};
pub use gtnh_domain::time::Timestamp;
pub use gtnh_domain::txn::{Phase, TxnErrorRecord, TxnState};
pub use gtnh_domain::version::{GtnhVersion, InstalledVersion, NightlyTag, ReleaseEntry};
pub use gtnh_domain::{
    DomainError, ErrorRecordReason, HashReason, HistoryEntryReason, InstanceReason, JournalReason,
    ManifestReason, ModIdReason, ModMetadataReason, NightlyTagReason, PlanReason,
    ProfileNameReason, ProfileReason, ReleaseLabelReason, RootIdentityReason, UuidReason,
    ValidationError, VersionReason,
};

/// Versione del tool, letta da Cargo.
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
