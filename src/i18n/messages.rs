use super::Language;
use std::borrow::Cow;

macro_rules! translations {
    ($($ru:literal => $en:literal,)+) => {
        pub(super) fn english(value: &str) -> Option<&'static str> {
            match value {
                $($ru => Some($en),)+
                _ => None,
            }
        }

        #[test]
        fn messages_are_complete() {
            for (ru, en) in [$(($ru, $en),)+] {
                assert!(!ru.trim().is_empty() && !en.trim().is_empty(), "{ru}");
                assert!(!en.contains(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')), "{en}");
                assert_eq!(crate::i18n::Language::En.message(ru), en);
            }
        }
    };
}

mod audio;
mod dynamic;
mod mobile;
mod providers;
mod storage;
mod streaming;
mod youtube;

impl Language {
    // Engine and plugin errors use the original Russian text across async boundaries.
    // Resolve them when displayed so queued notices also follow a language change.
    pub fn message(self, value: &str) -> Cow<'_, str> {
        if self == Self::Ru {
            return Cow::Borrowed(value);
        }
        let Some((prefix, detail)) = value.split_once(" · ") else {
            return part(value);
        };
        let label = self.provider(value);
        if label != value {
            return Cow::Borrowed(label);
        }
        // Track titles may contain separators and even be identical to a message.
        if matches!(prefix, "Скачано" | "Добавлено") {
            return Cow::Owned(format!("{} · {detail}", part(prefix)));
        }
        let mut result = String::with_capacity(value.len());
        result.push_str(&part(prefix));
        for item in detail.split(" · ") {
            result.push_str(" · ");
            result.push_str(&part(item));
        }
        Cow::Owned(result)
    }
}

fn english(value: &str) -> Option<&'static str> {
    app::english(value)
        .or_else(|| audio::english(value))
        .or_else(|| storage::english(value))
        .or_else(|| providers::english(value))
        .or_else(|| streaming::english(value))
        .or_else(|| youtube::english(value))
        .or_else(|| mobile::english(value))
}

fn part(value: &str) -> Cow<'_, str> {
    if let Some(text) = english(value) {
        return Cow::Borrowed(text);
    }
    if let Some(text) = dynamic::english(value) {
        return Cow::Owned(text);
    }
    Cow::Borrowed(Language::En.provider(value))
}

mod app {
    translations! {
            "Повторная инициализация" => "Nightingale is already starting",
            "Не удалось проверить автозапуск" => "Couldn’t check startup settings",
            "Недопустимые параметры пиксельной сетки" => "Invalid pixel grid settings",
            "Слишком длинное значение" => "This value is too long",
            "Не удалось сохранить общую тему" => "Couldn’t save the shared theme",
            "Локальная копия подключена" => "Local copy linked",
            "Правила фильтрации актуальны" => "Filter rules are up to date",
            "Время ожидания истекло. Обновите список или проверьте соединение" => "The request timed out. Refresh the list or check your connection",
            "Некорректное имя исполнителя" => "Invalid artist name",
            "Раздел недоступен у провайдера" => "This section is unavailable from the provider",
            "Не удалось обработать плейлист" => "Couldn’t process the playlist",
            "Провайдер вернул данные другого трека" => "The provider returned a different track",
            "Не выбран сервис" => "No service selected",
            "Не удалось прочитать условия смарт-плейлиста" => "Couldn’t read the smart playlist rules",
            "Провайдер вернул некорректный раздел каталога" => "The provider returned an invalid catalog section",
            "Провайдер вернул некорректный источник трека" => "The provider returned an invalid track source",
            "Трек уже есть в этом плейлисте" => "This track is already in the playlist",
            "Добавлено в плейлист" => "Added to playlist",
            "Все треки уже есть в этом плейлисте" => "All tracks are already in the playlist",
            "Удалено из плейлиста" => "Removed from playlist",
            "Получаем сведения о треке…" => "Getting track details…",
            "Кеш очищен" => "Cache cleared",
            "Резервная копия базы сохранена" => "Database backup saved",
            "Слишком длинный запрос" => "The query is too long",
            "Истекло время подбора музыки" => "Finding more music timed out",
            "Не удалось обновить подборку. Проверьте подключение и повторите попытку" => "Couldn’t refresh your recommendations. Check your connection and try again",
            "Соединение с источником прервано" => "Lost connection to the source",
            "Трек уже выбран" => "This track is already selected",
            "Трек будет следующим" => "This track will play next",
            "Добавлено в конец очереди" => "Added to the end of the queue",
            "У альбома нет доступных для очереди треков" => "No tracks from this album can be queued",
            "Очередь обновлена" => "Queue updated",
            "Не удалось обработать очередь" => "Couldn’t process the queue",
            "Не удалось найти продолжение очереди у провайдеров" => "No providers could find more music for the queue",
            "Недоступное качество" => "This quality is unavailable",
            "Нет подходящего формата" => "No suitable format available",
            "Для загрузки включите провайдер в настройках" => "Enable the provider in Settings to download",
            "Собираем всю музыку исполнителя…" => "Collecting all music by this artist…",
            "Вся музыка исполнителя уже скачана или в очереди" => "All music by this artist is already downloaded or queued",
            "Недоступно альбомов" => "Unavailable albums",
            "Проверяем доступные форматы…" => "Checking available formats…",
            "Завершите или отмените текущий вход" => "Finish or cancel the current sign-in first",
            "Введите OAuth-токен" => "Enter an OAuth token",
            "Автозапуск недоступен" => "Launch at login is unavailable",
            "Не удалось сохранить настройки" => "Couldn’t save settings",
            "Трек пропущен" => "Track skipped",
            "Добавлено в очередь" => "Added to queue",
            "Отправлено на загрузку" => "Queued for download",
            "Скачано" => "Downloaded",
            "Добавлено" => "Added",
            "вход отменён" => "sign-in canceled",
            "выход выполнен" => "signed out",
            "вход выполнен" => "signed in",
            "воспроизведение доступно" => "playback is available",
            "воспроизведение закрыто для этого аккаунта" => "playback is closed for this account",
            "сервис временно не отдаёт треки" => "the service isn’t providing tracks right now",
            "Не удалось проверить воспроизведение. Повторите позже" => "Couldn’t check playback. Try again later",
    }
}
