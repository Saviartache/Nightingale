package io.github.saviartache.nightingale

internal object DemoMusic {
    val providers = mapOf(
        "archive" to "Internet Archive",
        "audius" to "Audius",
        "hitmo" to "Hitmo",
        "soundcloud" to "SoundCloud",
        "youtube" to "YouTube Music",
        "zaycev" to "Zaycev.net",
    )
    val downloadable = listOf("direct", "hitmo", "youtube", "zaycev")
    val presets = listOf(
        "Нейтральный", "Рок", "Метал", "Поп", "Инди", "Электроника", "Танцевальная",
        "Хип-хоп", "R&B", "Джаз", "Классика", "Акустика", "Вокал", "Усиление баса", "Речь и подкасты",
    )

    private fun song(
        key: String, title: String, artist: String, album: String, seconds: Int,
        provider: String, favorite: Boolean = false, downloaded: Boolean = false,
    ) = Track(
        id = "$provider:$title",
        title = title,
        artist = artist,
        album = album,
        duration = seconds * 1000L,
        artwork = key,
        favorite = favorite,
        provider = provider,
        local = downloaded || provider == "local",
        quality = when (provider) {
            "local" -> "FLAC · 44 100 Гц"
            "youtube" -> "AAC · 128 кбит/с"
            else -> "MP3 · 320 кбит/с"
        },
    )

    val tracks = listOf(
        song("0", "Синий час", "Тихий берег", "По линии света", 234, "local", favorite = true),
        song("1", "Afterglow", "Luna Parade", "Coastal Radio", 203, "youtube"),
        song("2", "Высота", "Северный сад", "Выше крыш", 192, "hitmo", downloaded = true),
        song("3", "Paper Planes", "Eli North", "Still Motion", 266, "soundcloud", favorite = true),
        song("4", "Без слов", "Лето внутри", "Два на два", 217, "audius"),
        song("5", "Night Transit", "Orbit Avenue", "Inbound", 312, "youtube", favorite = true, downloaded = true),
        song("6", "До рассвета", "Пятый причал", "Маяки", 189, "zaycev"),
        song("7", "November Rainfall", "Theo Vale Trio", "Studio Sessions", 281, "archive"),
        song("2", "Там, где снег", "Северный сад", "Выше крыш", 244, "hitmo"),
        song("0", "Дальний свет", "Тихий берег", "По линии света", 178, "local"),
        song("5", "Last Platform", "Orbit Avenue", "Inbound", 258, "youtube"),
        song("3", "Homebound", "Eli North", "Still Motion", 211, "soundcloud"),
        song("4", "Август", "Лето внутри", "Два на два", 193, "zaycev", favorite = true),
        song("1", "Low Tide", "Luna Parade", "Coastal Radio", 227, "audius"),
        song("7", "Blue Room", "Theo Vale Trio", "Studio Sessions", 341, "archive"),
        song("6", "Имена", "Пятый причал", "Маяки", 204, "direct"),
    )
    val imports = listOf(
        song("4", "Окна на запад", "Лето внутри", "Два на два", 201, "local"),
        song("6", "Между островами", "Пятый причал", "Маяки", 283, "local"),
        song("1", "Sea Glass", "Luna Parade", "Coastal Radio", 238, "local"),
    )
    val yandex = song("2", "Под облаками", "Северный сад", "Выше крыш", 198, "yandex")
}
