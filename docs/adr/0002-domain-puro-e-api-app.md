# ADR 0002 — Domain puro e API `core::app`

**Stato**: Accettata (2026-12-01; P-A2)

## Problema

La TUI non deve toccare filesystem o rete; la logica non deve dipendere da Ratatui.

## Contesto

La TUI va testata con snapshot `insta` (M7) e il core deve funzionare anche senza TTY (U8).

## Alternative considerate

- La TUI chiama direttamente i servizi.
- La TUI dipende anche da `gtnh-domain`.

## Decisione

Il core espone solo `gtnh_core::app`: `Command` in ingresso, `Event` in uscita, re-export dei tipi del dominio. La TUI non dichiara `gtnh-domain`.

## Conseguenze

- **+** TUI testabile con eventi finti; un solo punto d'ingresso.
- **−** Ogni tipo del dominio usato dalla UI va re-esportato.
