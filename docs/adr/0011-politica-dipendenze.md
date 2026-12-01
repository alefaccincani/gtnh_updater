# ADR 0011 — Politica delle dipendenze

**Stato**: Accettata (M2-C, P-C1, 2026-12-01)

## Problema

Tenere piccola e verificata la superficie delle dipendenze.

## Contesto

ROADMAP §3.2 chiede di confermare ogni voce quando viene introdotta; MSRV 1.99.1.

## Alternative considerate

- Tutto lo stack subito in M2.

## Decisione

Ogni dipendenza entra nella milestone che la usa. M2: `serde`, `thiserror`, `hex`, `uuid` (dominio), `proptest` e `serde_json` (test). `semver` escluso (dimostrato inadatto), `futures` e `assert_fs` rinviati. `cargo deny` per licenze e advisory.

## Conseguenze

- **+** Ogni dipendenza ha un motivo scritto; build leggera.
- **−** Questa ADR va aggiornata a ogni milestone.
