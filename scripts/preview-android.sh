#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
if ! command -v gradle >/dev/null; then
    echo "Для веб-предпросмотра нужен Gradle 9.9.4. На macOS установите его через brew install gradle." >&2
    exit 1
fi
if [[ ! -r vendor/rust-ui-kit/assets/fonts/ZedMonoNerdFontMono-Regular.ttf ]]; then
    echo "Не найден шрифт Nightingale. Выполните git submodule update --init vendor/rust-ui-kit." >&2
    exit 1
fi
case "${1:-}" in
    --no-open) export NIGHTINGALE_PREVIEW_OPEN=0 ;;
    "") export NIGHTINGALE_PREVIEW_OPEN=1 ;;
    *) echo "Использование: bash scripts/preview-android.sh [--no-open]" >&2; exit 2 ;;
esac
export NIGHTINGALE_PREVIEW_PORT="${NIGHTINGALE_PREVIEW_PORT:-8090}"
if [[ ! "$NIGHTINGALE_PREVIEW_PORT" =~ ^[1-9][0-9]{0,4}$ ]] || (( NIGHTINGALE_PREVIEW_PORT > 65535 )); then
    echo "Некорректный порт предпросмотра" >&2
    exit 2
fi
echo "Nightingale · http://127.0.0.1:$NIGHTINGALE_PREVIEW_PORT/ · Ctrl+C для остановки"
exec gradle -p android/preview --console=plain --continuous wasmJsBrowserDevelopmentRun
