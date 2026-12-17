#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
bash vendor/rust-ui-kit/scripts/check-consumer.sh

if [[ $# == 0 ]]; then
    set -- --release
fi
for arg in "$@"; do
    case "$arg" in
        --release|-r) exec bash scripts/packaging/package.sh "$@" ;;
    esac
done
exec cargo build --locked --workspace "$@"
