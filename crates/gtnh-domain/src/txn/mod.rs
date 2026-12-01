//! Tipi del motore transazionale (design M2 §6). L'esecuzione è nel core (M4).

mod error_record;
mod journal;
mod op;
mod state;

pub use error_record::TxnErrorRecord;
pub use journal::{Journal, RootIdentity, StateChange, TxnKind, txn_dir};
pub use op::{JournalOp, JournalOpKind, ManifestEntry, Observed, OpStatus, Phase, PreState};
pub use state::{TxnEvent, TxnState};
