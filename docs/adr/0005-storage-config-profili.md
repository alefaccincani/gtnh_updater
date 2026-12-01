# ADR 0005 — Storage, config e profili

**Stato**: Accettata (D1, D3 2026-11-30; M2-B 2026-12-01)

## Problema

Dove e in che formato salvare lo stato del tool.

## Contesto

L'originale è portable e usa JSON; D3 esclude la migrazione della config legacy.

## Alternative considerate

- Solo JSON.
- Un unico file per tutti i profili.

## Decisione

Directory di piattaforma, modalità portable solo con il file `portable` accanto all'eseguibile. TOML con `schema_version` per config e profili (un file per profilo); JSON per journal, cronologia e stato nightly.

## Conseguenze

- **+** Config leggibile e modificabile a mano; `schema_version` permette migrazioni future.
- **−** Due formati da gestire; gli utenti della v0.5 rifanno il setup wizard.
