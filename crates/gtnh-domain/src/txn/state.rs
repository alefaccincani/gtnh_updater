//! Macchina a stati della transazione: tabella chiusa, nessun setter (M2-D).

use crate::error::DomainError;

/// Posizione di ogni evento in `TXN_EVENTS`. Il match è esaustivo: una variante nuova non
/// compila finché non ha una posizione qui e in `TXN_EVENTS`. Serve solo ai test di guardia.
#[cfg(test)]
const fn event_index(event: TxnEvent) -> usize {
    match event {
        TxnEvent::BeginPrepare => 0,
        TxnEvent::PrepareDone => 1,
        TxnEvent::BeginApply => 2,
        TxnEvent::Commit => 3,
        TxnEvent::Abort => 4,
        TxnEvent::RollbackDone => 5,
        TxnEvent::RollbackError => 6,
    }
}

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

#[cfg(test)]
mod tests {
    use super::{TXN_EVENTS, event_index};

    #[test]
    fn event_index_points_each_event_to_its_own_slot() {
        let indexes: Vec<usize> = TXN_EVENTS.iter().map(|event| event_index(*event)).collect();
        for (event, index) in TXN_EVENTS.iter().zip(&indexes) {
            assert_eq!(TXN_EVENTS[*index], *event);
        }
        let mut sorted = indexes;
        sorted.sort_unstable();
        assert_eq!(sorted, (0..TXN_EVENTS.len()).collect::<Vec<usize>>());
    }
}
