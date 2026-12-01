# ADR 0003 — Modello asincrono

**Stato**: Accettata (2026-12-01)

## Problema

I/O misto rete e filesystem con progresso in tempo reale.

## Contesto

Download paralleli (default 8); il motore transazionale deve essere testabile con fault injection deterministica (M4).

## Alternative considerate

- Tutto async, motore incluso.
- Tutto sincrono con thread.

## Decisione

tokio nel core per la rete; motore transazionale sincrono (`std::fs`) in `spawn_blocking`; TUI sincrona che legge gli eventi con `try_recv`. tokio entra in M3, quando serve.

## Conseguenze

- **+** Nessun `await` tra la registrazione dell'Intent e l'operazione; test M4 deterministici.
- **−** Due modelli di esecuzione; vanno evitate chiamate bloccanti nei task async.
