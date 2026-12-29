<div align="center">

<img src="assets/icon.svg" width="80" alt="">

# Nightingale

**Музыкальный плеер для локальных файлов и онлайн-сервисов.**

To switch to English, open **Настройки → Язык** and select **English**.

[![Rust 1.100.1](https://img.shields.io/badge/Rust-1.100.1-2563EB?style=flat-square&labelColor=242938&logo=rust&logoColor=white)](rust-toolchain.toml)
[![Windows x64](https://img.shields.io/badge/Windows-x64-2563EB?style=flat-square&labelColor=242938)](https://github.com/Saviartache/Nightingale/releases/latest/download/Nightingale.exe)
[![macOS ARM64](https://img.shields.io/badge/macOS-ARM64-2563EB?style=flat-square&labelColor=242938)](docs/packaging.md#запуск)
[![Linux x64](https://img.shields.io/badge/Linux-x64-2563EB?style=flat-square&labelColor=242938)](docs/packaging.md#запуск)
[![Android ARM64](https://img.shields.io/badge/Android-ARM64-2563EB?style=flat-square&labelColor=242938)](docs/ANDROID.md)

[Быстрый старт](#быстрый-старт) · [Возможности](#возможности) · [Технологии](#технологии) · [Сборка](#сборка-из-исходников) · [Документация](#документация)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/playlist-dark.svg">
  <img src="assets/screenshots/playlist-light.svg" width="740" alt="В плейлисте «Вечер в дороге» играет трек «За горизонтом»">
</picture>
<br>
<sub>В демонстрационном плейлисте собраны FLAC-файлы и треки из четырёх сервисов.</sub>

</div>

## Быстрый старт

1. [Скачайте Nightingale](https://github.com/Saviartache/Nightingale/releases/latest) для Windows, macOS или Linux и [запустите плеер](docs/packaging.md#запуск).
   Для Android доступна [тестовая версия](docs/ANDROID.md).
2. Перетащите аудиофайлы в окно или введите название трека в поиск и нажмите <kbd>Enter</kbd>.
3. Нажмите на строку трека, чтобы включить его. <kbd>Пробел</kbd> ставит музыку на паузу и возобновляет воспроизведение.
   Кнопка ⓘ справа открывает сведения о треке.

## Возможности

На **Главной** можно искать музыку сразу в YouTube Music, SoundCloud, Hitmo и Zaycev.net.
Для [Яндекс Музыки](docs/PROVIDERS.md#яндекс-музыка) нужен Плюс, для [Spotify](docs/PROVIDERS.md#spotify) — Premium.

| Задача                | Как это сделать                                                                                                    |
| --------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Собрать плейлист      | Нажмите **Новый плейлист** в боковом меню. Добавляйте треки кнопкой со списком и плюсом.                           |
| Слушать без интернета | Нажмите стрелку загрузки рядом с треком, если она доступна. Запись появится в разделе **Скачано**.                 |
| Скачать исполнителя   | Откройте страницу исполнителя в Hitmo и нажмите **Скачать всё**. Ход виден в разделе [**Загрузки**](docs/DOWNLOADS.md). |
| Открыть мини-плеер    | Нажмите <kbd>Ctrl</kbd>+<kbd>M</kbd> или <kbd>⌘</kbd>+<kbd>M</kbd> на Mac. Повторное нажатие вернёт основное окно. |
| Настроить звук        | Щёлкните правой кнопкой по динамику и выберите пресет эквалайзера или настройте 10 полос вручную.                  |
| Развернуть плеер      | Нажмите на обложку в нижней панели или <kbd>F11</kbd>. Для возврата нажмите <kbd>Esc</kbd>.                        |
| Показать трек в OBS   | Включите **Настройки → Виджет для OBS** и вставьте URL в источник «Браузер». [Оформление и HTML](docs/OBS.md)       |

<p align="center">
  <a href="assets/screenshots/mini-light.svg"><img src="assets/screenshots/mini-light.svg" width="46%" alt="Светлый мини-плеер с эквалайзером и очередью из восьми треков"></a>
  &nbsp;
  <a href="assets/screenshots/mini-dark.svg"><img src="assets/screenshots/mini-dark.svg" width="46%" alt="Тёмный мини-плеер с эквалайзером и очередью из восьми треков"></a>
  <br>
  <sub>Мини-плеер в светлой и тёмной темах. Очередь и эквалайзер можно скрыть по отдельности.</sub>
</p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="assets/screenshots/fullscreen.png">
    <img src="assets/screenshots/fullscreen.gif" width="740" alt="Полноэкранный плеер Nightingale с жёлтой уткой на обложке и золотистыми волнами на тёмном фоне">
  </picture>
  <br>
  <sub>В полноэкранном режиме обложка задаёт цвет волн, а музыка — их движение.</sub>
</p>

## Технологии

Плеер написан на Rust.
За интерфейс отвечают Iced и rust-ui-kit,
за звук — Rodio, за хранение медиатеки — SQLite.

## Сборка из исходников

Нужны rustup, [системные зависимости](docs/packaging.md#локальная-сборка) и доступ к приватному подмодулю `rust-ui-kit`. На Windows используйте Git Bash.

```sh
git clone --recurse-submodules git@github.com:Saviartache/Nightingale.git
cd Nightingale
./scripts/build.sh
```

Сборка появится в `dist/`. На Mac откройте `dist/Nightingale.app`.
Для запуска из исходников используйте `./scripts/run.sh`.

## Документация

[Плеер](docs/PLAYBACK.md) · [Музыкальные сервисы](docs/PROVIDERS.md) · [Загрузки](docs/DOWNLOADS.md) · [Хранилище](docs/STORAGE.md) · [Сборка и выпуск](docs/packaging.md) · [Архитектура](docs/ARCHITECTURE.md)
