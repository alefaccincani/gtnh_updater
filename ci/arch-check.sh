#!/usr/bin/env bash
# Verifica le regole di dipendenza del workspace (ADR 0001, 0002).
# L'output di cargo tree viene catturato prima del grep: con pipefail, `grep -q` in pipe
# può causare SIGPIPE su cargo tree, e un `!` davanti a una pipeline non attiva `set -e`.
set -euo pipefail

readonly DOMAIN_ALLOWED="hex serde thiserror uuid "

core_deps=$(cargo tree -p gtnh-core -e normal,build --target all --prefix none --format '{p}')
if grep -qE '^(ratatui|crossterm) v' <<<"$core_deps"; then
    echo "FAIL: gtnh-core dipende da ratatui/crossterm"
    exit 1
fi

domain_direct=$(cargo tree -p gtnh-domain -e normal --depth 1 --prefix none --format '{p}' \
    | tail -n +2 | awk '{print $1}' | sort -u | tr '\n' ' ')
if [ "$domain_direct" != "$DOMAIN_ALLOWED" ]; then
    echo "FAIL: dipendenze dirette di gtnh-domain: '$domain_direct' (ammesse: '$DOMAIN_ALLOWED')"
    exit 1
fi

tui_direct=$(cargo tree -p gtnh-tui -e normal --depth 1 --prefix none --format '{p}' | tail -n +2)
if grep -qE '^gtnh-domain v' <<<"$tui_direct"; then
    echo "FAIL: gtnh-tui dipende direttamente da gtnh-domain (usare i re-export di gtnh-core::app)"
    exit 1
fi

echo "OK: regole di dipendenza rispettate"
