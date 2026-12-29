use crate::i18n::Language;

labels! {
    no_track: "Нет трека", "No track selected";
    add_music: "Добавьте музыку", "Add music";
    add_to_queue: "Добавьте музыку в очередь", "Add music to the queue";
    picking_track: "Подбираем трек…", "Finding a track…";
    connecting: "Подключаемся…", "Connecting…";
    buffering: "Буферизация…", "Buffering…";
    now_playing: "Сейчас играет", "Now playing";
    service_unavailable: "Сервис недоступен", "Service unavailable";
    empty: "Пусто", "Empty";
    nothing_found: "Ничего не найдено", "No results";
    search_queue: "Поиск в очереди", "Search queue";
    lyrics: "Текст песни", "Lyrics";
    finding_lyrics: "Ищем текст на Genius…", "Searching Genius for lyrics…";
    follow_lyrics: "Вернуться к текущей строке", "Follow playback";
    lyrics_missing: "Текст не найден на Genius", "No lyrics found on Genius";
    lyrics_metadata: "Проверьте название трека и исполнителя", "Check the track title and artist";
    lyrics_failed: "Не удалось загрузить текст с Genius", "Couldn’t load lyrics from Genius";
    retry_lyrics: "Повторить поиск", "Search again";
    importing: "Импортируем музыку…", "Importing music…";
    drop_files: "Перетащите файлы сюда", "Drop files here";
    equalizer: "Эквалайзер", "Equalizer";
    auto_level: "Автоуровень", "Auto level";
    gain: "Усиление", "Preamp";
    decibels: "дБ", "dB";
    hertz: "Гц", "Hz";
    kilohertz: "кГц", "kHz";
    preamp_short: "Пред", "Pre";
    auto: "Авто", "Auto";
    on: "Вкл", "On";
    off: "Выкл", "Off";
    no_downloads: "Нет активных загрузок. Сохранённые файлы доступны в разделе «Скачано».",
        "No active downloads. Find your saved files under Downloaded.";
    mib: "МиБ", "MiB";
    kib_per_second: "КиБ/с", "KiB/s";
    remaining: "Осталось", "Time left";
    provider_disabled: "Провайдер отключён", "Provider disabled";
    queued: "В очереди", "Queued";
    paused: "Приостановлено", "Paused";
    downloading: "Скачивается", "Downloading";
    failed: "Не удалось", "Failed";
    awaiting_retry: "Ждут повтора", "Waiting to retry";
    retry_failed: "Повторить неудавшиеся", "Retry failed";
    pause_all: "Приостановить все", "Pause all";
    resume_all: "Продолжить все", "Resume all";
    clear_complete: "Убрать завершённые", "Clear finished";
    cancel_downloads: "Отменить все загрузки", "Cancel all downloads";
}

impl Language {
    pub(crate) fn retrying(self, attempt: usize, total: usize, error: &str) -> String {
        let label = self.pick("Повтор", "Retry");
        format!("{label} {attempt}/{total} · {}", self.message(error))
    }

    pub(crate) fn frequency(self, hz: u32) -> String {
        if hz < 1000 {
            hz.to_string()
        } else {
            format!("{}{}", hz / 1000, self.pick("к", "k"))
        }
    }
}
