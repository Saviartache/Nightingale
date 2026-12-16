use super::Language;
#[cfg(any(feature = "desktop", test))]
use std::fmt;

impl Language {
    // Plugin labels and stored quality descriptors are independent of the UI locale.
    pub fn provider(self, label: &str) -> &str {
        if self == Self::Ru {
            return label;
        }
        match label {
            "На устройстве" => "On this device",
            "Файл" => "File",
            "Аудио" => "Audio",
            "Прямые ссылки" => "Direct links",
            "Сервис недоступен" => "Service unavailable",
            "Яндекс Музыка" => "Yandex Music",
            "Яндекс" => "Yandex",
            "Яндекс ID" => "Yandex ID",
            "Вход в Яндекс Музыку" => "Yandex Music sign-in",
            "Spotify · Трек" => "Spotify · Track",
            "Spotify · Альбом" => "Spotify · Album",
            "Spotify · Плейлист" => "Spotify · Playlist",
            "Spotify трек" => "Spotify track",
            "Spotify альбом" => "Spotify album",
            "Spotify список" => "Spotify playlist",
            "Аудиофайлы по ссылкам HTTPS" => "Audio files from HTTPS links",
            "Поиск, подборки и плейлисты" => {
                "Search, recommendations and playlists"
            }
            "Поиск треков и исполнителей" => {
                "Search for tracks and artists"
            }
            "Треки, тренды и сеты. Звук AAC и MP3." => {
                "Tracks, trending music and sets. AAC and MP3 audio."
            }
            "Плюс · поиск и воспроизведение в Nightingale" => {
                "Plus · Search and play in Nightingale"
            }
            "По подписке · Яндекс Плюс" => {
                "Subscription required · Yandex Plus"
            }
            "Premium · поиск и воспроизведение в Nightingale" => {
                "Premium · Search and play in Nightingale"
            }
            "По подписке · Spotify Premium" => "Subscription required · Spotify Premium",
            _ => label,
        }
    }

    #[cfg(any(feature = "desktop", test))]
    pub(crate) fn quality(self, value: &str) -> impl fmt::Display + '_ {
        fmt::from_fn(move |f| {
            for (index, field) in value.split('·').map(str::trim).enumerate() {
                if index > 0 {
                    f.write_str(" · ")?;
                }
                if let Some((number, unit)) = field.rsplit_once(char::is_whitespace)
                    && number
                        .chars()
                        .all(|c| c.is_ascii_digit() || c.is_whitespace())
                {
                    let unit = match unit {
                        "кбит/с" | "kbps" | "kb/s" => self.pick("кбит/с", "kbps"),
                        "Гц" | "Hz" => self.pick("Гц", "Hz"),
                        other => other,
                    };
                    write!(f, "{number} {unit}")?;
                } else {
                    f.write_str(field)?;
                }
            }
            Ok(())
        })
    }
}
