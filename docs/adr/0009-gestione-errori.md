# ADR 0009 — Gestione degli errori

**Stato**: Accettata (2026-12-01)

## Problema

Diagnostica utile senza perdere il tipo dell'errore.

## Contesto

L'originale converte molti errori in avvisi e prosegue (R6, R8).

## Alternative considerate

- `anyhow` ovunque.
- Un unico enum di errore.

## Decisione

`ValidationError` e `DomainError` nel dominio; un enum per area nel core, aggregati in `CoreError` con codice stabile, categoria per la UI, flag di retry, `UserFacingError` e `TxnErrorRecord`. `anyhow` solo nel binario.

## Conseguenze

- **+** La UI decide le azioni in base alla categoria; il journal conserva la catena delle cause.
- **−** Più tipi e conversioni da mantenere.
