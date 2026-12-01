# ADR 0001 — Workspace a tre crate

**Stato**: Accettata (2026-12-01; struttura da ROADMAP §3.1)

## Problema

I confini tra moduli devono essere imposti, non solo convenuti.

## Contesto

L'originale carica 18 file nello stesso scope `$script:` e non ha confini reali (R13).

## Alternative considerate

- Un unico crate con moduli.
- Quattro o più crate (infrastruttura separata dal core).

## Decisione

Tre crate: `gtnh-domain`, `gtnh-core`, `gtnh-tui`, con dipendenze solo `tui → core → domain`.

## Conseguenze

- **+** Il compilatore e `ci/arch-check.sh` verificano i confini.
- **−** Più manifest da mantenere; i tipi esposti alla UI vanno re-esportati.
