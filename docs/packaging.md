# Сборка установщиков Nightingale

Клиент использует приватный подмодуль `Saviartache/rust-iced-ui`. Для сборки
нужен доступ на чтение к обоим репозиториям. GitHub Actions читает
репозиторий клиента со штатным токеном и получает зафиксированную в Git
ревизию UI-Kit отдельным шагом checkout. Для UI-Kit используется
[deploy key](https://docs.github.com/en/authentication/connecting-to-github-with-ssh/managing-deploy-keys)
только на чтение. Его приватная часть хранится в секрете Actions
`NIGHTINGALE_UI_DEPLOY_KEY` репозитория Nightingale. Оба шага отключают
сохранение учётных данных Git.

## Локальная сборка

После `git submodule update --init --recursive` и `rustup toolchain install`
используйте `./scripts/build.sh` для сборки и `./scripts/run.sh` для запуска.
Первый скрипт передаёт аргументы Cargo, например `./scripts/build.sh --release`.
Второй передаёт аргументы приложению.

## Установщики

Для упаковки нужны CMake 3.27 или новее и `jq`. CMake запускает сборку
release и получает из вывода Cargo путь к иконкам из `assets/icon.svg`.
Для Windows сборка создаёт многоразмерный ICO, для Linux устанавливает SVG и PNG,
а для macOS упаковывает ICNS в `.app` для Dock.

Силуэт из `assets/tray.svg` встраивается в приложение отдельно. В строке меню
macOS его окрашивает система. На Windows цвет зависит от темы панели задач,
на Linux от темы рабочего стола. Контрастный кант на Linux помогает различить
птицу, если у панели свой фон.

| Система | Инструменты и библиотеки | Пакет |
|---|---|---|
| macOS ARM64, x86_64 | Xcode Command Line Tools, `codesign`, `productbuild` | `.pkg` |
| Windows x64 | MSVC, Windows SDK, [Inno Setup](https://jrsoftware.org/isdl.php) 6 или 7 | `.exe` |
| Ubuntu 24.04 x64 | ALSA, D-Bus, GTK 3, X11, Wayland, EGL, dpkg-dev | `.deb` |

Точный список пакетов Ubuntu приведён в [workflow](../.github/workflows/desktop.yml).
Для трея на Linux нужны панель с поддержкой AppIndicator и библиотека
`libayatana-appindicator3-1` или `libappindicator3-1`. При установке из
`.deb` пакетный менеджер подтянет библиотеку автоматически.

```sh
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
cmake -S scripts/packaging -B target/packaging
```

На macOS запустите `cmake --build target/packaging --target package`.
На Windows и Linux запустите
`cpack --config target/packaging/CPackConfig.cmake -C Release`.
Пакеты появятся в `target/installers`. Приложение macOS также доступно в
`target/packaging/stage/Nightingale.app`.

## Выпуск

Обновления веток, включая `main`, не запускают GitHub Actions.
Для сборки четырёх пакетов вручную выберите **Nightingale installers**
и нажмите **Run workflow**. Отправка тега версии также запускает сборку.
Только тег вида `vX.Y.Z`, совпадающий
с версией приложения, запускает публикацию GitHub Release. Публикация
происходит после успешной проверки всех платформ. В описание выпуска входят
контрольные суммы SHA-256.

Для macOS используется локальная подпись ad hoc. Нотаризация Apple, подпись
Developer ID Installer и Windows Authenticode требуют сертификатов владельца
и в эту конфигурацию не входят. При запуске скачанных установщиков система
может показать предупреждение или заблокировать установку.
