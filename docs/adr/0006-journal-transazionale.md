# ADR 0006 — Journal transazionale

**Stato**: Accettata (ROADMAP §3.3, M2-D, P-D1, P-D2, P-D3, 2026-12-01)

## Problema

Un update interrotto non deve lasciare l'istanza in uno stato misto.

## Contesto

Difetti R1–R6 dell'originale: snapshot parziali senza ripristino, rollback "cancella e copia" senza journal, snapshot precedente cancellato prima del nuovo.

## Alternative considerate

- Snapshot ZIP.
- Copia completa dell'istanza.
- Snapshot copy-on-write del filesystem.

## Decisione

Journal `txn.json` con Intent/Done/Undone, snapshot come prima sotto-fase di `Applying`, rimozione = spostamento nello snapshot, cancellazione definitiva solo in stati terminali, rollback idempotente, nessun completamento in avanti. Dettagli: `docs/TRANSACTION_MODEL.md`.

## Conseguenze

- **+** R1–R6 impossibili per costruzione; errori persistiti nel journal; regole verificate nel dominio a ogni modifica e lettura.
- **−** Spazio occupato dagli snapshot fino al commit successivo; atomicità solo per singola operazione.
