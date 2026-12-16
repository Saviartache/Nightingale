# Сборка и выпуск Nightingale

## Запуск

Скачайте исполняемый файл для своей системы. Установка не нужна.
Медиатека и настройки остаются в [каталоге данных](STORAGE.md).

| Система | Скачать |
|---|---|
| Windows x64 | [Nightingale.exe](https://github.com/Saviartache/Nightingale/releases/latest/download/Nightingale.exe) |
| macOS на Apple Silicon | [Nightingale-macos-arm64](https://github.com/Saviartache/Nightingale/releases/latest/download/Nightingale-macos-arm64) |
| macOS на Intel | [Nightingale-macos-x64](https://github.com/Saviartache/Nightingale/releases/latest/download/Nightingale-macos-x64) |
| Linux x64 | [Nightingale-linux-x64](https://github.com/Saviartache/Nightingale/releases/latest/download/Nightingale-linux-x64) |

На Windows откройте EXE. На macOS и Linux откройте терминал в папке загрузки
и выполните `chmod +x Nightingale-linux-x64`, затем `./Nightingale-linux-x64`,
подставив имя скачанного файла.

На Linux нужны системные библиотеки ALSA, D-Bus, GTK 3 и оконной системы.
Для трея нужны панель с поддержкой AppIndicator и библиотека
`libayatana-appindicator3-1` или `libappindicator3-1`.

Для macOS используется локальная подпись ad hoc. Нотаризация Apple и подпись
Windows Authenticode не настроены, поэтому система может предупредить о
неизвестном издателе или заблокировать запуск.

## Обновления

При запуске Nightingale проверяет последний стабильный выпуск на GitHub.
В **Настройках** рядом с номером версии можно отключить автоматическую
проверку или нажать **Проверить**. Если закрыть предложение, кнопка
**Обновить** останется в настройках.

После подтверждения плеер скачает файл для вашей системы в папку с программой.
Для этого нужны права на запись в эту папку. Nightingale сверит размер и SHA-256
с данными GitHub, сохранит сеанс, заменит файл и перезапустится.
Имя файла не изменится. Если новую версию не удастся запустить, плеер
попытается вернуть прежний файл.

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

Готовый файл находится в `target/release/` и называется `Nightingale.exe`
на Windows или `Nightingale` на macOS и Linux.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release --bin Nightingale
```

## Выпуск

Обновления веток, включая `main`, не запускают сборку десктопного клиента.
Для ручной сборки выберите **release** и нажмите **Run workflow**.
Исполняемые файлы останутся в артефактах запуска.

Отправка тега `vX.Y.Z`, совпадающего с версией в `Cargo.toml`, запускает
публикацию GitHub Release. После успешной сборки всех четырёх вариантов
GitHub опубликует исполняемые файлы и добавит суммы SHA-256 в описание выпуска.
