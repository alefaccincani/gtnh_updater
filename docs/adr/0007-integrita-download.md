# ADR 0007 — Integrità dei download

**Stato**: Accettata (D4 2026-11-30; U1, U2, U8 2026-12-01)

## Problema

Alcuni artefatti non hanno hash pubblicati.

## Contesto

I pack 2.9.2 non hanno `.sha256`; Maven pubblica solo `.sha1`.

## Alternative considerate

- Blocco sempre.
- Validazione strutturale dello ZIP al posto dell'hash.

## Decisione

Pack senza sidecar: avviso (`PlanWarning::UnverifiedPack`). `.sha1` Maven 404: conferma esplicita (`UnverifiedArtifacts`). Errore di rete o 5xx sull'hash: retry, poi blocco (`HashUnavailable`). Hash errato: blocco. Senza TTY le conferme arrivano solo da flag CLI.

## Conseguenze

- **+** Nessun fallback silenzioso; ogni caso finisce nel log e nella cronologia (`unverified`).
- **−** Pack senza `.sha256` installati senza verifica (rischio accettato con D4).
