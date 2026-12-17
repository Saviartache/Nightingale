# Сборка и выпуск Nightingale

## Запуск

Скачайте файл для своей системы из [последнего выпуска](https://github.com/Saviartache/Nightingale/releases/latest).
Медиатека и настройки остаются в [каталоге данных](STORAGE.md).

| Система | Файл |
|---|---|
| Windows x64 | `Nightingale.exe` |
| macOS на Apple Silicon | `Nightingale-macos-arm64.zip` |
| Linux x64 | `Nightingale-linux-x64.tar.gz` |

На Windows откройте EXE. На Mac распакуйте ZIP, перенесите `Nightingale.app`
в «Программы» и откройте двойным щелчком.

На Linux распакуйте архив в отдельную папку и запустите `./nightingale`.
Для запуска из меню поместите `nightingale` в каталог из `PATH`,
`nightingale.desktop` в `~/.local/share/applications/`, а `nightingale.png`
в `~/.local/share/icons/hicolor/512x512/apps/`.

На Linux нужны системные библиотеки ALSA, D-Bus, GTK 3 и оконной системы.
Для X11 установите `libxkbcommon-x11.so.0` (в Ubuntu и Debian пакет `libxkbcommon-x11-0`).
Для трея нужны панель с поддержкой AppIndicator и библиотека
`libayatana-appindicator3-1` или `libappindicator3-1`.

Для macOS используется локальная подпись ad hoc. Нотаризация Apple и подпись
Windows Authenticode не настроены, поэтому система может предупредить о
неизвестном издателе или заблокировать запуск.

## Обновления

Для перехода с отдельных исполняемых файлов версии 0.1.5 на архивы
в macOS и Linux один раз скачайте новую версию вручную. Данные сохранятся.

При запуске Nightingale проверяет последний стабильный выпуск на GitHub.
В **Настройках** рядом с номером версии можно отключить автоматическую
проверку или нажать **Проверить**. Если закрыть предложение, кнопка
**Обновить** останется в настройках.

После подтверждения плеер скачает пакет в папку с программой. Для этого нужны
права на запись в эту папку. Nightingale сверит размер и SHA-256 с данными
GitHub, сохранит сеанс и перезапустится. В macOS обновляется целиком подписанное
приложение `.app`, в Linux и Windows заменяется исполняемый файл.
Если запуск не удастся, плеер попытается вернуть прежнюю версию.

## Локальная сборка

Клиент использует приватный подмодуль `Saviartache/rust-iced-ui`. Для сборки
нужен доступ на чтение к обоим репозиториям. GitHub Actions читает
репозиторий клиента и получает зафиксированную в Git ревизию UI-Kit
отдельным шагом checkout. Для UI-Kit используется
[deploy key](https://docs.github.com/en/authentication/connecting-to-github-with-ssh/managing-deploy-keys)
только на чтение.

Для упаковки нужен `jq`. Для Windows нужны Git Bash, MSVC и Windows SDK,
для macOS — Apple Silicon и Xcode Command Line Tools.
Список пакетов для Ubuntu 24.04 приведён в [workflow](../.github/workflows/desktop.yml).

После `git submodule update --init --recursive` и `rustup toolchain install`
запустите `./scripts/build.sh` или `./scripts/build.sh --release`.
В `dist/` появится файл для текущей системы из таблицы выше.
На macOS там же останется готовое к запуску приложение `Nightingale.app`.
Для запуска в режиме разработки используйте `./scripts/run.sh`.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
./scripts/build.sh --release
```

## Выпуск

Обновления веток, включая `main`, не запускают сборку десктопного клиента.
Для ручной сборки выберите **release** и нажмите **Run workflow**.
Пакеты останутся в артефактах запуска.

Отправка тега `vX.Y.Z`, совпадающего с версией в `Cargo.toml`, запускает
публикацию GitHub Release. После успешной сборки трёх вариантов
GitHub опубликует пакеты и добавит суммы SHA-256 в описание выпуска.
