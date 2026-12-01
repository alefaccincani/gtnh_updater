# ADR 0012 — Baseline delle config per transazione

**Stato**: Accettata (P-B1, 2026-12-01)

## Problema

Il rilevamento delle modifiche di config (F27) ha bisogno di un riferimento affidabile.

## Contesto

Nell'originale `.gtnh-config-baseline.zip` viene sovrascritto prima dell'estrazione, non entra nello snapshot e il rollback non lo ripristina (R15).

## Alternative considerate

- Un file "corrente" nella radice, incluso nello snapshot.
- La cache del pack precedente (usata dall'originale per il canale Release).

## Decisione

La baseline sta in `.gtnh-updater/txn/<TxnId>/baseline/` della transazione che l'ha installata; quella valida è la baseline dell'ultimo commit. Si rimuove con il purge dello snapshot della sua transazione. La baseline legacy non viene letta né toccata (D3).

## Conseguenze

- **+** Rollback e fallimenti non richiedono alcun ripristino; nessuna baseline incoerente.
- **−** Una baseline per transazione trattenuta; l'uso per il canale Release va confermato in M5.
