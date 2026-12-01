//! Snapshot della transazione precedente: resta finché il nuovo commit non è completato (R3).

use crate::ids::TxnId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotStatus {
    /// Disponibile per il rollback, oppure trattenuto per mancata conferma U5.
    Retained,
    /// Purge avviato dopo il commit: all'avvio si riprende (idempotente).
    PurgePending,
    Purged,
}

impl SnapshotStatus {
    /// Retained → PurgePending → Purged; ripetere lo stesso stato è ammesso.
    pub fn can_become(self, next: SnapshotStatus) -> bool {
        use SnapshotStatus as S;
        self == next
            || matches!(
                (self, next),
                (S::Retained, S::PurgePending) | (S::PurgePending, S::Purged)
            )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PreviousSnapshot {
    txn_id: TxnId,
    status: SnapshotStatus,
}

impl PreviousSnapshot {
    pub fn new(txn_id: TxnId, status: SnapshotStatus) -> Self {
        Self { txn_id, status }
    }

    pub fn txn_id(&self) -> TxnId {
        self.txn_id
    }

    pub fn status(&self) -> SnapshotStatus {
        self.status
    }

    pub(crate) fn with_status(self, status: SnapshotStatus) -> Self {
        Self { status, ..self }
    }
}
