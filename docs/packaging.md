# Сборка и выпуск Nightingale

## Архивы

Скачайте архив из [GitHub Releases](https://github.com/Saviartache/Nightingale/releases/latest)
и распакуйте в удобную папку. Nightingale запускается без установки.
Медиатека и настройки остаются в [каталоге данных](STORAGE.md).

| Система | Архив | Что запустить |
|---|---|---|
| Windows x64 | `nightingale-<версия>-windows-x64.zip` | `Nightingale.exe` |
| macOS на Apple Silicon | `nightingale-<версия>-macos-arm64.zip` | `Nightingale.app` |
| macOS на Intel | `nightingale-<версия>-macos-x64.zip` | `Nightingale.app` |
| Linux x64 | `nightingale-<версия>-linux-x64.tar.gz` | `./nightingale` |

На Linux нужны системные библиотеки ALSA, D-Bus, GTK 3 и оконной системы.
Для трея нужны панель с поддержкой AppIndicator и библиотека
`libayatana-appindicator3-1` или `libappindicator3-1`. Файлы `nightingale.desktop`
и `nightingale.png` предназначены для добавления приложения в меню рабочего стола.

Для macOS используется локальная подпись ad hoc. Нотаризация Apple и подпись
Windows Authenticode не настроены, поэтому система может предупредить о
неизвестном издателе или заблокировать запуск.

## Локальная сборка

Клиент использует приватный подмодуль `Saviartache/rust-iced-ui`. Для сборки
нужен доступ на чтение к обоим репозиториям. GitHub Actions читает
репозиторий клиента и получает зафиксированную в Git ревизию UI-Kit
отдельным шагом checkout. Для UI-Kit используется
[deploy key](https://docs.github.com/en/authentication/connecting-to-github-with-ssh/managing-deploy-keys)
только на чтение.

Для Windows нужны MSVC и Windows SDK, для macOS — Xcode Command Line Tools.
Список пакетов для Ubuntu 24.04 приведён в [workflow](../.github/workflows/desktop.yml).

После `git submodule update --init --recursive` и `rustup toolchain install`
используйте `./scripts/build.sh` для сборки и `./scripts/run.sh` для запуска.
Первый скрипт передаёт аргументы Cargo, например `./scripts/build.sh --release`.
Второй передаёт аргументы приложению.

## Упаковка

Для упаковки нужны CMake 3.27 или новее и `jq`. Скрипт собирает приложение
в режиме release и создаёт в `dist/` архив для текущей системы. Значок из
`assets/icon.svg` встраивается в EXE на Windows, сохраняется в PNG на Linux
и попадает в ресурсы приложения в формате ICNS на macOS.

Силуэт из `assets/tray.svg` встраивается в приложение отдельно. В строке меню
macOS его окрашивает система. На Windows цвет зависит от темы панели задач,
на Linux от темы рабочего стола. Контрастный кант на Linux помогает различить
птицу, если у панели свой фон.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
cmake -P scripts/packaging/archive.cmake
```

## Выпуск

Обновления веток, включая `main`, не запускают GitHub Actions.
Для ручной сборки выберите **release** и нажмите **Run workflow**.
Архивы останутся в артефактах запуска. При сборке ветки в именах архивов
вместо версии используется короткий хеш коммита.

Отправка тега `vX.Y.Z`, совпадающего с версией в `Cargo.toml`, запускает
публикацию GitHub Release. После проверки распакованных приложений на всех
четырёх платформах в релиз попадут архивы и файл контрольных сумм `SHA256SUMS`.
