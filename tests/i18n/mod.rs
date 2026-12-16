use super::Language::{En, Ru};
use crate::core::equalizer::Preset;

mod coverage;

#[test]
fn localized_music_metadata_preserves_the_original_values() {
    let value = "256 кбит/с · 44100 Гц";
    assert_eq!(En.quality(value).to_string(), "256 kbps · 44100 Hz");
    assert_eq!(Ru.quality(value).to_string(), value);
    assert_eq!(Ru.quality("256 kb/s · 44100 Hz").to_string(), value);
    assert_eq!(
        En.quality("FLAC · 44 100 Гц").to_string(),
        "FLAC · 44 100 Hz"
    );
    assert_eq!(Ru.quality("48 000 Hz").to_string(), "48 000 Гц");
    assert_eq!(En.quality("код Гц").to_string(), "код Гц");
    assert_eq!(
        En.quality("Lossless · 24 bit").to_string(),
        "Lossless · 24 bit"
    );
    assert_eq!(En.provider("Яндекс Музыка"), "Yandex Music");
    assert_eq!(En.provider("Spotify · Альбом"), "Spotify · Album");
    assert_eq!(En.provider("Другой сервис"), "Другой сервис");
    for preset in Preset::ALL {
        assert_eq!(preset.label(Ru), preset.to_string());
        assert!(!preset.label(En).is_empty());
        assert!(preset.label(En).is_ascii());
    }
}

#[test]
fn user_supplied_titles_and_external_details_are_never_translated_as_messages() {
    assert_eq!(
        En.message("Скачано · Плейлист пуст"),
        "Downloaded · Плейлист пуст"
    );
    assert_eq!(
        En.message("Добавлено · Вход отменён · Яндекс Музыка"),
        "Added · Вход отменён · Яндекс Музыка"
    );
    assert_eq!(
        En.message("unexpected error (123)"),
        "unexpected error (123)"
    );
    assert_eq!(
        Ru.message("Не удалось открыть аудиофайл"),
        "Не удалось открыть аудиофайл"
    );
}

#[test]
fn dynamic_notices_translate_counts_errors_and_provider_names() {
    for (ru, en) in [
        (
            "Обработано файлов 2 из 4 · Нет аудиоданных",
            "Files processed · 2 of 4 · No audio data",
        ),
        ("Добавлено в плейлист 5 из 8", "Added to playlist · 5 of 8"),
        ("1 байт", "1 byte"),
        ("128 байт", "128 bytes"),
        (
            "Трек пропущен · Страница YouTube недоступна · HTTP 404",
            "Track skipped · YouTube page unavailable · HTTP 404",
        ),
        (
            "Войдите в «Яндекс Музыка» в настройках провайдеров",
            "Sign in to Yandex Music in provider settings",
        ),
        (
            "Включите «SoundCloud» в настройках провайдеров",
            "Enable SoundCloud in provider settings",
        ),
        (
            "Яндекс Музыка · вход выполнен до перезапуска. Сеанс уже изменился",
            "Yandex Music · signed in until restart. The session has already changed",
        ),
        (
            "Не удалось подключиться к Яндекс Музыка",
            "Couldn’t connect to Yandex Music",
        ),
        ("Выберите от 1 до 512 треков", "Select 1 to 512 tracks"),
        (
            "Сервер отклонил запрос (403 Forbidden)",
            "The server rejected the request (403 Forbidden)",
        ),
    ] {
        assert_eq!(En.message(ru), en);
        assert_eq!(Ru.message(ru), ru);
    }
}
