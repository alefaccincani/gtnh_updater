# ADR 0008 — Filesystem e identità della radice

**Stato**: Accettata (M2-A, U6, U7, 2026-12-01)

## Problema

`rename` affidabili, fallback tra filesystem diversi, riconoscere la radice al recovery.

## Contesto

Istanze in container e pannelli di hosting; file bloccati su Windows (antivirus, indexer, gioco aperto).

## Alternative considerate

- Directory della transazione accanto all'istanza.
- Identità basata sugli ID di file del sistema operativo.

## Decisione

`<radice>/.gtnh-updater/txn/<TxnId>/`, marker `instance.json` con UUID permanente, identità = path canonico + UUID. `CopyThenDelete` su `EXDEV`; retry solo sulle sharing violation di Windows. Il trait `Fs` esiste solo per la fault injection.

## Conseguenze

- **+** Stesso filesystem nel caso normale; nessun `unsafe` né dipendenza di piattaforma.
- **−** `.gtnh-updater` finisce nei backup dei pannelli; un marker copiato con l'istanza è distinto solo dal path.
