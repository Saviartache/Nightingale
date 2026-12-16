// Each label requires both translations. Views borrow the selected static string.
macro_rules! labels {
    ($($key:ident: $ru:literal, $en:literal;)*) => {
        impl crate::i18n::Language {
            $(
                pub(crate) const fn $key(self) -> &'static str {
                    self.pick($ru, $en)
                }
            )*
        }

        #[test]
        fn labels_are_complete() {
            for (key, ru, en) in [$( (stringify!($key), $ru, $en), )*] {
                assert!(!ru.trim().is_empty() && !en.trim().is_empty(), "{key}");
                assert!(!en.contains(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')), "{key}");
            }
        }
    };
}

mod catalog;
mod dialogs;
mod playback;
mod settings;
mod updates;

labels! {
    open_failed: "Не удалось открыть медиатеку", "Couldn’t open your library";
    saving_changes: "Сохраняем изменения…", "Saving changes…";
    error: "Ошибка", "Error";
    done: "Готово", "Done";
    search_or_link: "Поиск или ссылка", "Search or paste a link";
    home: "Главная", "Home";
    library: "Медиатека", "Library";
    favorites: "Избранное", "Favorites";
    history: "История", "History";
    queue: "Очередь", "Queue";
    downloads: "Загрузки", "Downloads";
    downloaded: "Скачано", "Downloaded";
    services: "Сервисы", "Services";
    quick_access: "Быстрый доступ", "Quick access";
    settings: "Настройки", "Settings";
    collapse: "Свернуть", "Collapse";
    all_services: "Все сервисы", "All services";
    player: "Плеер", "Player";
    on_device: "На устройстве", "On this device";
    new_playlist: "Новый плейлист", "New playlist";
    move_up: "Переместить выше", "Move up";
    move_down: "Переместить ниже", "Move down";
    alphabetical: "По алфавиту", "Sort A–Z";
    disable_plugin: "Отключить плагин", "Disable plugin";
    show_app: "Показать Nightingale", "Show Nightingale";
    previous_track: "Предыдущий трек", "Previous track";
    play_pause: "Воспроизвести / Пауза", "Play / Pause";
    next_track: "Следующий трек", "Next track";
    quit_app: "Выйти из Nightingale", "Quit Nightingale";
    import_music: "Импорт музыки", "Import music";
    audio: "Аудио", "Audio";
}
