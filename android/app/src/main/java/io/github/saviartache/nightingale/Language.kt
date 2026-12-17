package io.github.saviartache.nightingale

internal data class LocalizedMessage(val ru: String, val en: String) {
    fun text(language: Language) = language.pick(ru, en)
}

internal enum class Language(val code: String, val label: String) {
    En("en", "English"),
    Ru("ru", "Русский");

    companion object {
        fun from(code: String?) = entries.firstOrNull { it.code == code } ?: Ru
    }

    fun pick(ru: String, en: String) = if (this == En) en else ru

    val settings get() = pick("Настройки", "Settings")
    val language get() = pick("Язык", "Language")
    val changeTheme get() = pick("Сменить тему", "Change theme")
    val playback get() = pick("Воспроизведение", "Playback")
    val services get() = pick("Сервисы", "Services")
    val yandexMusic get() = pick("Яндекс Музыка", "Yandex Music")
    val signIn get() = pick("Войти", "Sign in")
    val signOut get() = pick("Выйти", "Sign out")
    val token get() = pick("OAuth-токен", "OAuth token")
    val subscription get() = pick(
        "Для прослушивания нужна подписка Плюс. Вход действует до завершения процесса.",
        "Playback requires Yandex Plus. You’ll stay signed in until the app closes.",
    )
    val equalizer get() = pick("Эквалайзер", "Equalizer")
    val speed get() = pick("Скорость", "Speed")
    val menu get() = pick("Меню", "Menu")
    val home get() = pick("Главная", "Home")
    val newForYou get() = pick("Новое для вас", "New for you")
    val allTracks get() = pick("Все треки", "All tracks")
    val library get() = pick("Медиатека", "Library")
    val favorites get() = pick("Избранное", "Favorites")
    val player get() = pick("Плеер", "Player")
    val history get() = pick("История", "History")
    val recent get() = pick("Недавно слушали", "Recently played")
    val queue get() = pick("Очередь", "Queue")
    val onDevice get() = pick("На устройстве", "On this device")
    val downloads get() = pick("Загрузки", "Downloads")
    val importFiles get() = pick("Импорт файлов", "Import files")
    val openFiles get() = pick("Открыть файлы", "Open files")
    val playlists get() = pick("Плейлисты", "Playlists")
    val playlist get() = pick("Плейлист", "Playlist")
    val myPlaylists get() = pick("Мои плейлисты", "My playlists")
    val newPlaylist get() = pick("Новый плейлист", "New playlist")
    val firstPlaylist get() = pick("Создать первый плейлист", "Create your first playlist")
    val deletePlaylist get() = pick("Удалить плейлист", "Delete playlist")
    val confirmDelete get() = pick("Удалить плейлист?", "Delete playlist?")
    val delete get() = pick("Удалить", "Delete")
    val create get() = pick("Создать", "Create")
    val cancel get() = pick("Отмена", "Cancel")
    val close get() = pick("Закрыть", "Close")
    val dismiss get() = pick("Закрыть уведомление", "Dismiss notification")
    val playlistName get() = pick("Название", "Name")
    val addToPlaylist get() = pick("В плейлист", "Add to playlist")
    val removeFromPlaylist get() = pick("Убрать из плейлиста", "Remove from playlist")
    val favorite get() = pick("В избранное", "Add to favorites")
    val unfavorite get() = pick("Убрать из избранного", "Remove from favorites")
    val actions get() = pick("Действия", "Actions")
    val append get() = pick("В конец очереди", "Add to end of queue")
    val clearQueue get() = pick("Очистить очередь", "Clear queue")
    val download get() = pick("Скачать", "Download")
    val downloaded get() = pick("Скачано", "Downloaded")
    val downloading get() = pick("Скачивание", "Downloading")
    val queued get() = pick("В очереди", "Queued")
    val paused get() = pick("Пауза", "Paused")
    val error get() = pick("Ошибка", "Error")
    val kib get() = pick("КиБ", "KiB")
    val resume get() = pick("Продолжить", "Resume")
    val pauseDownload get() = pick("Приостановить", "Pause download")
    val cancelDownload get() = pick("Отменить загрузку", "Cancel download")
    val allServices get() = pick("Все сервисы", "All services")
    val search get() = pick("Поиск", "Search")
    val searchHint get() = pick("Поиск или ссылка", "Search or paste a link")
    val shortSearchHint get() = pick("Поиск / URL", "Search / URL")
    val find get() = pick("Найти", "Search")
    val loadMore get() = pick("Загрузить ещё", "Load more")
    val back get() = pick("Назад", "Back")
    val playFirst get() = pick("Слушать с начала", "Play from the start")
    val listen get() = pick("Слушать", "Play")
    val play get() = pick("Воспроизвести", "Play")
    val pause get() = pick("Пауза", "Pause")
    val previous get() = pick("Предыдущий трек", "Previous track")
    val next get() = pick("Следующий трек", "Next track")
    val shuffle get() = pick("Перемешать", "Shuffle")
    val stopShuffle get() = pick("Отключить перемешивание", "Turn off shuffle")
    val repeatQueue get() = pick("Повтор очереди", "Repeat queue")
    val repeatTrack get() = pick("Повтор трека", "Repeat track")
    val repeatOff get() = pick("Повтор выключен", "Repeat off")
    val expand get() = pick("Развернуть плеер", "Expand player")
    val collapse get() = pick("Свернуть плеер", "Collapse player")
    val connecting get() = pick("Подключаем аудиопоток…", "Connecting to audio stream…")
    val nowPlaying get() = pick("Сейчас играет", "Now playing")
    val soundSettings get() = pick("Настройки звука", "Sound settings")
    val sound get() = pick("Звук", "Sound")
    val seek get() = pick("Перемотка", "Seek")
    val audioBusy get() = pick("Звук занят другим приложением", "Another app is using audio")
    val noPlayback get() = pick("Служба воспроизведения недоступна", "Playback service unavailable")

    fun emptyPage(page: String) = when (page) {
        "home" -> pick("Пока нет новых песен", "No new songs yet") to pick(
            "Ищем песни исполнителей из ваших плейлистов, избранного и загрузок, а также тех, кого вы часто слушаете.",
            "We look for songs by artists in your playlists, favorites and downloads, plus artists you play often.",
        )
        "queue" -> pick("Очередь пуста", "Queue is empty") to
            pick("Выберите трек или добавьте его через меню.", "Select a track or add one from its menu.")
        "search" -> pick("Нет совпадений", "No matches") to
            pick("Попробуйте другое название трека или исполнителя.", "Try another track title or artist.")
        "downloads" -> pick("Нет загрузок", "No downloads") to
            pick("Скачанные треки можно слушать без интернета.", "Download tracks to listen offline.")
        "favorites" -> pick("Нет избранных треков", "No favorites yet") to
            pick("Нажмите звезду рядом с названием трека.", "Tap the star next to a track title.")
        "history" -> pick("История пуста", "No listening history") to
            pick("Здесь появятся прослушанные треки.", "Tracks you play will appear here.")
        "playlist" -> pick("Плейлист пуст", "Playlist is empty") to
            pick("Добавьте треки через меню рядом с названием.", "Use the menu next to a track title to add it.")
        else -> "Nightingale" to pick(
            "Найдите музыку, вставьте ссылку или откройте файлы на устройстве.",
            "Search for music, paste a link or open files on your device.",
        )
    }

    // Keep service and preset identifiers unchanged across searches and native commands.
    fun provider(value: String) = if (this == Ru) value else when (value) {
        "На устройстве" -> onDevice
        "Яндекс Музыка" -> yandexMusic
        "Файл" -> "File"
        "Аудио" -> "Audio"
        "Яндекс" -> "Yandex"
        "Прямые ссылки" -> "Direct links"
        else -> value
    }

    fun preset(value: String) = when {
        value.isEmpty() -> pick("Выключен", "Off")
        this == Ru -> value
        else -> when (value) {
            "Нейтральный" -> "Flat"
            "Свой" -> "Custom"
            "Рок" -> "Rock"
            "Метал" -> "Metal"
            "Поп" -> "Pop"
            "Инди" -> "Indie"
            "Электроника" -> "Electronic"
            "Танцевальная" -> "Dance"
            "Хип-хоп" -> "Hip-hop"
            "Джаз" -> "Jazz"
            "Классика" -> "Classical"
            "Акустика" -> "Acoustic"
            "Вокал" -> "Vocals"
            "Усиление баса" -> "Bass boost"
            "Речь и подкасты" -> "Speech & podcasts"
            else -> value
        }
    }

    fun quality(value: String) = when (this) {
        En -> value.replace(" кбит/с", " kbps").replace(" Гц", " Hz")
        Ru -> value.replace(" kbps", " кбит/с").replace(" kb/s", " кбит/с").replace(" Hz", " Гц")
    }
}
