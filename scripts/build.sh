#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
bash vendor/rust-ui-kit/scripts/check-consumer.sh
exec cargo build --locked --workspace "$@"
