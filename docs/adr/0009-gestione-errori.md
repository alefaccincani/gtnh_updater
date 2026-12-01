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

## Aggiornamento 2026-12-01 (revisione M2)

**Codici stabili per il dominio.** Ogni `DomainError` ha un codice proprio: `domain.validation`, `domain.unprotected_op`, `domain.reserved_path`, `domain.invalid_plan`, `domain.plan_not_approvable`, `domain.invalid_transition`, `domain.invalid_journal`. Il codice generico `domain.rule` è stato rimosso (M-13). `ValidationError` ha un solo codice, `domain.validation`.

**Categoria.** `ValidationError` ha categoria `Validation`. Le altre regole del dominio e `TxnError` hanno categoria `Transaction`. Le altre aree hanno una categoria ciascuna.

**Due flag, non uno.** `UserFacingError` porta:

- `retryable`: il core può riprovare da solo. Vale per gli errori di rete (timeout, connessione, corpo interrotto, 5xx) e per `FsError::SharingViolation`.
- `recoverable`: l'utente può fare qualcosa per proseguire, come ispezionare la transazione, liberare spazio, chiudere l'altra istanza o dare una conferma.

Ogni errore `retryable` è anche `recoverable`. Il codice lo garantisce: per la rete e per `SharingViolation` `is_recoverable` restituisce `true` nei casi retryable.

**Regola per area** (`is_recoverable` in `crates/gtnh-core/src/app/error.rs`):

| Area | Recoverable |
|---|---|
| Validazione e dominio | solo `PlanNotApprovable` (conferme mancanti) |
| Filesystem | `SharingViolation` e `DiskFull`; no `Io` e `CrossDevice` |
| Rete | timeout, connessione, corpo interrotto, 5xx; no 4xx e HTML al posto del file |
| Integrità | mai |
| Transazione | solo `Locked` |
| Recovery | sempre |
| Config | mai |
| Piattaforma | `InstanceRunning`, `InsufficientSpace`, `LockHeld`; no `Unsupported` |

**URL sicuri.** `SafeUrl` rimuove query string, frammento e credenziali (`utente:password@`). La rimozione delle credenziali è fail-closed: toglie tutto fino all'ultimo `@` prima della query, perché una password con `/` non codificato sposterebbe la fine apparente dell'authority. Costo accettato: un `@` nel percorso fa perdere nel log la parte che lo precede (revisione finale M2, F3). I caratteri di controllo diventano la sequenza `%XX` dei byte UTF-8, così un messaggio non può forgiare righe o sequenze di controllo del terminale. Gli errori HTTP usano `SafeUrl` nei campi `url` (L-11, H-5).

**Motivi tipizzati (decisione dell'utente, #7).** I campi `reason` di `ValidationError` e `DomainError` sono enum dedicati, definiti in `crates/gtnh-domain/src/error/reason.rs`: 16 enum, uno per variante (es. `ModIdReason`, `PlanReason`, `JournalReason`). Il loro `Display` produce lo stesso testo italiano di prima. Il core e i test confrontano la variante, non il testo. Gli enum sono re-esportati da `gtnh_domain` e da `gtnh_core::app`. Resta `&'static str` solo `ValidationError::Hash::algorithm`, che non è un motivo.
