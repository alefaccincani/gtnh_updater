#!/usr/bin/env bash
# Toolchain e MSRV coincidono (D12): rust-toolchain.toml e workspace.package.rust-version.
set -euo pipefail

readonly EXPECTED="1.99.1"
toolchain=$(sed -nE 's/^channel = "([^"]+)"$/\1/p' rust-toolchain.toml)
msrv=$(sed -nE 's/^rust-version = "([^"]+)"$/\1/p' Cargo.toml)

if [ "$toolchain" != "$EXPECTED" ] || [ "$msrv" != "$EXPECTED" ]; then
    echo "FAIL: toolchain='$toolchain' rust-version='$msrv' (atteso $EXPECTED)"
    exit 1
fi
echo "OK: toolchain e MSRV = $EXPECTED"
