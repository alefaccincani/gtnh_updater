# ADR 0010 — Toolchain, lint e CI

**Stato**: Accettata (D9, D12, U9; dettagli 2026-12-01)

## Problema

Qualità costante su tre sistemi operativi.

## Contesto

Sviluppo su macOS, utenti soprattutto Windows e Linux.

## Alternative considerate

- Job MSRV separato.
- Branch protection.

## Decisione

Toolchain e MSRV 1.99.1 (`rust-toolchain.toml`), edition 2024, resolver 3. CI: fmt, clippy e test su Ubuntu, Windows e macOS; `cargo deny`; controlli di toolchain e architettura. Lint di workspace che vietano `unsafe`, `unwrap`, `expect`, `panic`, `todo`, `unimplemented`, `dbg`. PR in bozza senza merge; job verdi controllati a mano (U9).

## Conseguenze

- **+** Regressioni di piattaforma viste subito; poiché toolchain = MSRV, ogni job verifica anche l'MSRV.
- **−** CI più lenta; ogni file in `tests/` dichiara `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]`.
