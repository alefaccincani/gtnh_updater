# ADR 0004 — Canali e versioni

**Stato**: Accettata (D2 2026-11-30; tipi 2026-12-01)

## Problema

Rappresentare release e nightly e ordinare correttamente le versioni.

## Contesto

Formati reali dalla version history (42 versioni): `2.9.0-RC-1` e `2.8.0-rc-2` (maiuscole miste), `2.5.0-RC1`, e `2.4.1` etichettata Beta senza suffisso.

## Alternative considerate

- Crate `semver`.
- Tipo di release ricavato dalla sola stringa.

## Decisione

`Channel { Release, Daily, Experimental }`, `NightlyChannel` per i manifest, `GtnhVersion` con ordinamento proprio (beta < rc < release, numero confrontato numericamente, maiuscole ignorate), `ReleaseEntry` che ricava `ReleaseKind` da etichetta e suffisso.

## Conseguenze

- **+** Ordinamento corretto, dimostrato da test: `semver` sbaglia `2.9.0-beta-3 < 2.9.0-RC-1` e `beta-9 < beta-10`.
- **−** Parser e ordinamento da mantenere a mano; il formato dei tag nightly è provvisorio fino a M3.
