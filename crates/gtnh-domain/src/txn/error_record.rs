//! Errore persistito nel journal (M2-D): append-only, con stato, fase e operazione.

use super::{Phase, TxnState};
use crate::error::ValidationError;
use crate::time::Timestamp;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TxnErrorRecord {
    at: Timestamp,
    state: TxnState,
    phase: Option<Phase>,
    op_seq: Option<u64>,
    /// Codice stabile prodotto dal core (es. `io`, `conflict`, `identity_mismatch`).
    kind: String,
    detail: String,
    os_code: Option<i32>,
}

impl TxnErrorRecord {
    pub fn new(
        at: Timestamp,
        state: TxnState,
        phase: Option<Phase>,
        op_seq: Option<u64>,
        kind: String,
        detail: String,
        os_code: Option<i32>,
    ) -> Result<Self, ValidationError> {
        if kind.trim().is_empty() {
            return Err(ValidationError::ErrorRecord {
                reason: "tipo di errore vuoto",
            });
        }
        Ok(Self {
            at,
            state,
            phase,
            op_seq,
            kind,
            detail,
            os_code,
        })
    }

    pub fn state(&self) -> TxnState {
        self.state
    }

    pub fn phase(&self) -> Option<Phase> {
        self.phase
    }

    pub fn op_seq(&self) -> Option<u64> {
        self.op_seq
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn detail(&self) -> &str {
        &self.detail
    }
}
