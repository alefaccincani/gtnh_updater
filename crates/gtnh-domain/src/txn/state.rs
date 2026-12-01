//! Macchina a stati della transazione: tabella chiusa, nessun setter (M2-D).

use crate::error::DomainError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TxnState {
    Created,
    /// Preflight e staging: l'istanza non viene toccata.
    Preparing,
    Prepared,
    /// Snapshot → Apply → RestoreCustom → Patch → Verify (P-D3: lo snapshot è qui).
    Applying,
    Committed,
    /// Recuperabile: un errore durante il rollback lascia la transazione qui.
    RollingBack,
    RolledBack,
    /// Fallita prima dell'apply: istanza intatta, nessun rollback.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TxnEvent {
    BeginPrepare,
    PrepareDone,
    BeginApply,
    Commit,
    /// Errore, annullamento o crash rilevato al recovery.
    Abort,
    RollbackDone,
    /// Errore durante il rollback: la transazione resta in `RollingBack`.
    RollbackError,
}

/// Tutti gli eventi, per la verifica delle cronologie. Un evento nuovo va aggiunto qui:
/// la tabella di `transition` lo obbliga già a essere gestito in ogni stato.
pub(crate) const TXN_EVENTS: [TxnEvent; 7] = [
    TxnEvent::BeginPrepare,
    TxnEvent::PrepareDone,
    TxnEvent::BeginApply,
    TxnEvent::Commit,
    TxnEvent::Abort,
    TxnEvent::RollbackDone,
    TxnEvent::RollbackError,
];

impl TxnState {
    /// Tabella delle transizioni, letta per stato di partenza. Ogni coppia (stato, evento)
    /// è esplicita: una variante nuova non compila finché non è gestita.
    pub fn transition(self, event: TxnEvent) -> Result<TxnState, DomainError> {
        use TxnEvent as E;
        use TxnState as S;
        let invalid = || DomainError::InvalidTransition { from: self, event };
        match self {
            S::Created => match event {
                E::BeginPrepare => Ok(S::Preparing),
                E::Abort => Ok(S::Failed),
                E::PrepareDone | E::BeginApply | E::Commit | E::RollbackDone | E::RollbackError => {
                    Err(invalid())
                }
            },
            S::Preparing => match event {
                E::PrepareDone => Ok(S::Prepared),
                E::Abort => Ok(S::Failed),
                E::BeginPrepare
                | E::BeginApply
                | E::Commit
                | E::RollbackDone
                | E::RollbackError => Err(invalid()),
            },
            S::Prepared => match event {
                E::BeginApply => Ok(S::Applying),
                E::Abort => Ok(S::Failed),
                E::BeginPrepare
                | E::PrepareDone
                | E::Commit
                | E::RollbackDone
                | E::RollbackError => Err(invalid()),
            },
            S::Applying => match event {
                E::Commit => Ok(S::Committed),
                E::Abort => Ok(S::RollingBack),
                E::BeginPrepare
                | E::PrepareDone
                | E::BeginApply
                | E::RollbackDone
                | E::RollbackError => Err(invalid()),
            },
            S::RollingBack => match event {
                E::RollbackDone => Ok(S::RolledBack),
                E::RollbackError => Ok(S::RollingBack),
                E::BeginPrepare | E::PrepareDone | E::BeginApply | E::Commit | E::Abort => {
                    Err(invalid())
                }
            },
            S::Committed | S::RolledBack | S::Failed => Err(invalid()),
        }
    }

    /// Vero se esiste un evento che porta da `self` a `next` in un solo passo.
    pub(crate) fn leads_to(self, next: TxnState) -> bool {
        TXN_EVENTS
            .iter()
            .any(|event| self.transition(*event).is_ok_and(|reached| reached == next))
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Committed | Self::RolledBack | Self::Failed)
    }

    /// All'avvio, questi stati bloccano ogni modifica all'istanza finché l'utente non sceglie
    /// "Riprendi rollback" o "Ispeziona".
    pub fn blocks_operations(self) -> bool {
        matches!(self, Self::Applying | Self::RollingBack)
    }
}
