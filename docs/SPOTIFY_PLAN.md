# План развития по мотивам bloodify

Основа — [bloodify](https://github.com/awesamarth/bloodify) v0.2.2, коммит `033a371`, лицензия MIT.
Ссылки на его исходники закреплены за этим коммитом. Переносим поведение, а не текст.
Если код близок к источнику, добавляем уведомление MIT © 2026 Awesamarth.
Запасной плеер Spotify Soloist решено не подключать.

## 1. Работа с аккаунтом — готово

Поведение описано в [документации провайдеров](PROVIDERS.md#закрытое-воспроизведение).

| Правило | Источник |
| --- | --- |
| Отказ аккаунту отличается от сбоя сети и недоступного трека | [app/bloodify/player.blood:20-21](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/player.blood#L20-L21) |
| Сразу после входа ключ проверяется без воспроизведения | [app/bloodify/spotify.blood:269-307](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/spotify.blood#L269-L307) |
| Аккаунт закрыт, только если прямо отказано на **двух разных** треках | [app/bloodify/spotify.blood:284-292](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/spotify.blood#L284-L292) |
| Прямой отказ — это только код `(0, 1)` | [librespot/session.blood:679-695](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/librespot/session.blood#L679-L695) |
| Тишина 6 секунд или другой ответ ничего не доказывает, проверка повторится при следующем запуске | [app/bloodify/spotify.blood:278-288](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/spotify.blood#L278-L288) |
| Если ключи в этом сеансе уже выдавались, отказ временный | [app/bloodify/spotify.blood:326-337](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/spotify.blood#L326-L337) |
| Удачная проверка запоминается за аккаунтом | [app/bloodify/hear.blood:164-166](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/hear.blood#L164-L166) |
| При отказе или сбое сети трек остаётся на месте, очередь не пролистывается | [app/bloodify/hear.blood:228-245](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/hear.blood#L228-L245) |

Осталось передать точный код отказа через PR в [форк librespot](https://github.com/LargeModGames/spotatui-librespot)
и проверить поведение на реальном закрытом аккаунте.

## 2. Медиатека Spotify

Сейчас доступны часто прослушиваемые треки, поиск и ссылки. Идеи берём из bloodify, но
работаем через Web API: внутренние методы Spotify меняются без предупреждения
([librespot/graph.blood:1-20](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/librespot/graph.blood#L1-L20)).

| Шаг | Содержание | Источник |
| --- | --- | --- |
| G1 | «Любимые треки» постранично, через готовые методы `library` и `favorites` | [librespot/library.blood:12-160](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/librespot/library.blood#L12-L160) |
| G2 | Плейлисты, альбомы и артисты аккаунта | [librespot/lists.blood:127-401](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/librespot/lists.blood#L127-L401) |
| G3 | Поставить и снять отметку «нравится» | [librespot/library.blood:12-160](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/librespot/library.blood#L12-L160) |
| G4 | Больше 500 записей в списке, загрузка по мере прокрутки | [librespot/lists.blood:127-401](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/librespot/lists.blood#L127-L401) |
| G5 | Изменение своих плейлистов с отменой | [librespot/edit.blood:125-401](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/librespot/edit.blood#L125-L401) |

Для G1 нужно право `user-library-read`, для G3 — `user-library-modify`, для G5 — права на
изменение плейлистов. Перед шагом сверить их и доступность методов для новых приложений с
[официальным списком](https://developer.spotify.com/documentation/web-api/concepts/scopes).
Новые права требуют повторного согласия, поэтому запрашивать их вместе, а старый вход
сохранять рабочим для воспроизведения.

Не переносим: папки, закрепления через внутренний API, события dealer и
зашифрованный дисковый кеш песен ([librespot/keep.blood:1-20](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/librespot/keep.blood#L1-L20)). Последний похож на скачивание, которое
наш клиент для Spotify не поддерживает.

## 3. Интерфейс

Каждый элемент сначала появляется в [vendor/rust-ui-kit](../vendor/rust-ui-kit) с примером в галерее, затем
обновляется подмодуль и экран клиента. Начинать с [vendor/rust-ui-kit/AGENTS.md](../vendor/rust-ui-kit/AGENTS.md).

Порядок — от наибольшей пользы при малом риске.

| № | Что понравилось | Как сделать у нас | Источник |
| --- | --- | --- | --- |
| H1 | Играющая строка: цвет, значок звука при воспроизведении, пауза при наведении | расширить `media::tracks::Track` | [app/bloodify/draw/page.blood:342-393](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/page.blood#L342-L393) |
| H2 | Недоступный трек приглушён, причина в подсказке | состояние `unavailable` у той же строки | [app/bloodify/draw/page.blood:342-393](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/page.blood#L342-L393) |
| H3 | Тонкая линия времени по верхнему краю плеера | вариант `media::timeline` | [app/bloodify/draw/bar.blood:16-45](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/bar.blood#L16-L45) |
| H4 | Шапка альбома и плейлиста: крупная обложка, название, число треков, кнопка запуска | новый `media::header` | [app/bloodify/draw/page.blood:193-258](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/page.blood#L193-L258) |
| H5 | Мягкий фон страницы в цвет обложки с плавной сменой | цвет один раз при декодировании обложки, контраст по теме | [app/bloodify/draw/page.blood:11-25](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/page.blood#L11-L25), [app/bloodify/covers.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/covers.blood) |
| H6 | Главная: приветствие, плитки недавнего, полки «Для вас» и «Новое» | новые `media::tile` и `media::shelf`, данные из истории и рекомендаций | [app/bloodify/draw/home.blood:4-50](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/home.blood#L4-L50), [app/bloodify/draw/page.blood:437-480](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/page.blood#L437-L480) |
| H7 | Палитра команд ⌘K / Ctrl+K: команды, плейлисты, треки | составить из `Modal` и `ChoiceList::virtualized` | [app/bloodify/palette.blood:4-106](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/palette.blood#L4-L106) |
| H8 | Фильтры медиатеки «Плейлисты / Альбомы / Артисты» и закрепления в боковом меню | `ButtonGroup` в [src/app/ui/sidebar.rs](../src/app/ui/sidebar.rs), закрепления локально | [app/bloodify/draw/sidebar.blood:17-99](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/sidebar.blood#L17-L99) |
| H9 | Нажатие на строку текста перематывает трек | событие строки в `media::lyrics` | [app/bloodify/draw/right.blood:178-258](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/right.blood#L178-L258) |
| H10 | Обложка плейлиста из четырёх обложек | `media::mosaic`, кеш готового изображения | [app/bloodify/covers.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/covers.blood) |
| H11 | Сортировка по столбцам и дата добавления | заголовки списка с направлением | [app/bloodify/draw/page.blood:268-331](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/page.blood#L268-L331) |

Шрифты сохраняем свои. Крупные заголовки с засечками — часть облика bloodify.

### Визуализатор

У нас есть `PixelGrid` и линии с настройками. Добавляем сигналы и сцены.

| № | Шаг | Источник |
| --- | --- | --- |
| H12 | Проверка вспышек: не больше трёх в секунду, в тестах всех сцен | [visuals/flash.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/flash.blood) |
| H13 | Ритм: доля, фаза и темп. Считать вне аудиопотока, только пока сцена видна | [visuals/beat.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/beat.blood) |
| H14 | Удары: бочка, малый, тарелки | [visuals/drums.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/drums.blood) |
| H15 | Нарастание, дроп и смена части | [visuals/drop.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/drop.blood), [visuals/parts.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/parts.blood) |
| H16 | Цвета сцены из обложки с проверкой контраста | [visuals/cover.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/cover.blood) |
| H17 | Две новые сцены: «Туннель» и «Плавление», затем остальные | [visuals/looks/tunnel.wgsl](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/looks/tunnel.wgsl), [visuals/looks/melt.wgsl](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/looks/melt.wgsl) |
| H18 | Выбор сцены и ползунки поверх картинки, скрываются без движения мыши | [app/bloodify/draw/stage.blood:4-111](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/draw/stage.blood#L4-L111) |

[src/core/engine/meter.rs](../src/core/engine/meter.rs) сейчас отдаёт четыре уровня. Для H13 ему понадобится
ограниченное кольцо сэмплов без блокировок. Обработчик звука не анализирует ритм.
H12 идёт первым, а при системной настройке «Уменьшить движение» сцена остаётся спокойной.
Если GPU не успевает, снижать внутреннее разрешение: [app/bloodify/screen.blood:123-135](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/app/bloodify/screen.blood#L123-L135).
Для сцен из H17, перенесённых близко к тексту, добавить уведомление MIT.

Пользовательские шейдеры WGSL ([visuals/visual.blood](https://github.com/awesamarth/bloodify/blob/033a3712e2231d8a26f0102d34bb88c4e8eba99a/visuals/visual.blood)) не переносим: это чужой код на GPU и
отдельная поддержка.

**Проверка каждого шага:** светлая и тёмная темы, узкое окно, клавиатура, снимок в
`tests/app`, `./scripts/check.sh --kit-only` в ките. Для H5, H6 и H13–H17 измерить время
кадра и память до и после.

## 4. Проверки каждого шага

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets
bash vendor/rust-ui-kit/scripts/check-consumer.sh
```

Сборки с отдельными фичами перечислены в [ARCHITECTURE.md](ARCHITECTURE.md) и CI. После изменений в `core` и `plugins` проверить и сборку Android.

В журнал не попадают имя аккаунта, токены и URI треков.
