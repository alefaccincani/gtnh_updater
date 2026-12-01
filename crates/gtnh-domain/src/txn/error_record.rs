//! Errore persistito nel journal (M2-D): append-only, con stato, fase e operazione.

use super::{Phase, TxnState};
use crate::error::{ErrorRecordReason, ValidationError};
use crate::time::Timestamp;

/// Errore registrato durante una transazione. Le invarianti sul contesto (operazione e stato
/// presenti nel journal) sono verificate da `Journal::record_error` e `Journal::validate`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "TxnErrorRecordRepr", into = "TxnErrorRecordRepr")]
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

#[derive(serde::Serialize, serde::Deserialize)]
struct TxnErrorRecordRepr {
    at: Timestamp,
    state: TxnState,
    phase: Option<Phase>,
    op_seq: Option<u64>,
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
                reason: ErrorRecordReason::EmptyKind,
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

    pub fn at(&self) -> Timestamp {
        self.at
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

    pub fn os_code(&self) -> Option<i32> {
        self.os_code
    }
}

impl TryFrom<TxnErrorRecordRepr> for TxnErrorRecord {
    type Error = ValidationError;
    fn try_from(r: TxnErrorRecordRepr) -> Result<Self, Self::Error> {
        Self::new(
            r.at, r.state, r.phase, r.op_seq, r.kind, r.detail, r.os_code,
        )
    }
}

impl From<TxnErrorRecord> for TxnErrorRecordRepr {
    fn from(e: TxnErrorRecord) -> Self {
        Self {
            at: e.at,
            state: e.state,
            phase: e.phase,
            op_seq: e.op_seq,
            kind: e.kind,
            detail: e.detail,
            os_code: e.os_code,
        }
    }
}
