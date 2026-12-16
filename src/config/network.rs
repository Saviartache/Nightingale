#[cfg(feature = "youtube")]
const YOUTUBE_CDN: &str = ".googlevideo.com";

#[cfg(feature = "audius")]
pub(crate) const AUDIUS_CDN: &str =
    "validator.eeba4a6ca56a0d87af802270217c2a51.r2.cloudflarestorage.com";

#[cfg(feature = "audius")]
pub(crate) fn audius_content(path: &str) -> Option<&str> {
    let (bucket, cid) = path.strip_prefix('/')?.split_once('/')?;
    let valid = matches!(bucket.len(), 3 | 5)
        && bucket.bytes().all(|b| b.is_ascii_alphanumeric())
        && matches!(cid.len(), 46 | 62)
        && cid.bytes().all(|b| b.is_ascii_alphanumeric());
    valid.then_some(cid)
}

#[cfg(feature = "soundcloud")]
pub(crate) fn soundcloud_media(host: &str, path: &str) -> bool {
    host == "cf-media.sndcdn.com"
        && path.strip_prefix('/').is_some_and(|file| {
            let id = file.strip_suffix(".128.mp3").unwrap_or(file);
            id.len() == 12 && id.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

#[cfg(feature = "soundcloud")]
const SOUNDCLOUD_HLS: &str = "playback.media-streaming.soundcloud.cloud";

#[cfg(feature = "soundcloud")]
pub(crate) fn soundcloud_hls(host: &str, path: &str) -> bool {
    if host != SOUNDCLOUD_HLS || path.len() > 512 {
        return false;
    }
    let Some((directory, file)) = path.rsplit_once('/') else {
        return false;
    };
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    };
    let Some((name, suffix)) = file.rsplit_once('.') else {
        return false;
    };
    directory.starts_with('/')
        && directory[1..].split('/').all(valid)
        && valid(name)
        && matches!(suffix, "m3u8" | "mp4" | "m4s")
}

#[cfg(feature = "zaycev")]
pub(crate) fn zaycev_cdn(host: &str) -> bool {
    host.strip_prefix("zaycev.")
        .and_then(|s| s.strip_suffix(".zerocdn.com"))
        .is_some_and(|node| {
            (1..=63).contains(&node.len()) && node.bytes().all(|c| c.is_ascii_alphanumeric())
        })
}

/// Exact public hosts eligible for the system tunnel's RFC 2544 address range.
pub(crate) const TUNNEL_HOSTS: &[&str] = &[
    "upload.wikimedia.org",
    #[cfg(feature = "archive")]
    "archive.org",
    #[cfg(feature = "audius")]
    "api.audius.co",
    #[cfg(feature = "audius")]
    "creatornode.audius.co",
    #[cfg(feature = "audius")]
    AUDIUS_CDN,
    #[cfg(feature = "soundcloud")]
    "m.soundcloud.com",
    #[cfg(feature = "soundcloud")]
    "api-mobi.soundcloud.com",
    #[cfg(feature = "soundcloud")]
    "feeds.soundcloud.com",
    #[cfg(feature = "soundcloud")]
    "cf-media.sndcdn.com",
    #[cfg(feature = "soundcloud")]
    "api.soundcloud.com",
    #[cfg(feature = "soundcloud")]
    "secure.soundcloud.com",
    #[cfg(feature = "soundcloud")]
    SOUNDCLOUD_HLS,
    #[cfg(feature = "soundcloud")]
    "i1.sndcdn.com",
    #[cfg(feature = "soundcloud")]
    "i2.sndcdn.com",
    #[cfg(feature = "soundcloud")]
    "i3.sndcdn.com",
    #[cfg(feature = "soundcloud")]
    "i4.sndcdn.com",
    #[cfg(feature = "spotify")]
    "api.spotify.com",
    #[cfg(feature = "spotify")]
    "accounts.spotify.com",
    #[cfg(feature = "spotify")]
    "i.scdn.co",
    #[cfg(feature = "spotify")]
    "image-cdn-ak.spotifycdn.com",
    #[cfg(feature = "spotify")]
    "image-cdn-fa.spotifycdn.com",
    #[cfg(feature = "yandex")]
    "api.music.yandex.net",
    #[cfg(all(feature = "desktop", feature = "yandex"))]
    "oauth.yandex.ru",
    #[cfg(feature = "yandex")]
    "avatars.yandex.net",
    #[cfg(feature = "yandex")]
    "storage.mds.yandex.net",
    #[cfg(feature = "yandex")]
    "mds.storage.yandex.net",
    #[cfg(feature = "adblock")]
    "easylist.to",
    #[cfg(feature = "adblock")]
    "easylist-downloads.adblockplus.org",
    #[cfg(feature = "youtube")]
    "www.youtube.com",
    #[cfg(feature = "youtube")]
    "music.youtube.com",
    #[cfg(feature = "youtube")]
    "i.ytimg.com",
    #[cfg(feature = "hitmo")]
    "music.hitmo.net",
    #[cfg(feature = "hitmo")]
    "s1.hitmo.net",
    #[cfg(feature = "hitmo")]
    "p1.hitmo.net",
    #[cfg(feature = "hitmo")]
    "d1.hitmo.net",
    #[cfg(feature = "zaycev")]
    "zaycev.net",
    #[cfg(feature = "zaycev")]
    "cdnimg.zaycev.net",
    #[cfg(feature = "zaycev")]
    "dl.zaycev.net",
];

pub(crate) const TUNNEL_SUFFIXES: &[&str] = &[
    #[cfg(feature = "archive")]
    ".us.archive.org",
    #[cfg(feature = "youtube")]
    YOUTUBE_CDN,
    #[cfg(feature = "services")]
    ".bandcamp.com",
    #[cfg(feature = "services")]
    ".promodj.com",
];

#[cfg(feature = "services")]
pub(crate) const SERVICE_HOSTS: &[&str] = &[
    "music.amazon.com",
    "m.media-amazon.com",
    "images-na.ssl-images-amazon.com",
    "play.anghami.com",
    "artwork.anghami.com",
    "audiomack.com",
    "i.audiomack.com",
    "bandcamp.com",
    "f1.bcbits.com",
    "f2.bcbits.com",
    "f4.bcbits.com",
    "t4.bcbits.com",
    "www.boomplay.com",
    "source.boomplaymusic.com",
    "www.deezer.com",
    "cdn-images.dzcdn.net",
    "e-cdns-images.dzcdn.net",
    "www.jamendo.com",
    "ccmusicsearch.com",
    "usercontent.jamendo.com",
    "prod-1.storage.jamendo.com",
    "www.jiosaavn.com",
    "c.saavncdn.com",
    "music.mts.ru",
    "www.melon.com",
    "m2.melon.com",
    "cdnimg.melon.co.kr",
    "www.mixcloud.com",
    "thumbnailer.mixcloud.com",
    "music.163.com",
    "p1.music.126.net",
    "p2.music.126.net",
    "p3.music.126.net",
    "p4.music.126.net",
    "www.pandora.com",
    "content-images.p-cdn.com",
    "promodj.com",
    "open.qobuz.com",
    "static.qobuz.com",
    "y.qq.com",
    "y.gtimg.cn",
    "101.ru",
    "cdnec3.101.ru",
    "cdnec5.101.ru",
    "pub0101.101.ru",
    "pub0102.101.ru",
    "srv11.gpmradio.ru",
    "www.realrocks.ru",
    "files.realrocks.ru",
    "tidal.com",
    "resources.tidal.com",
    "tophit.com",
    "vk.com",
    "music.wink.ru",
    "zvuk.com",
    "cdn-zvuk.com",
    "cdn-zvooq.com",
];

/// Trusted CDN suffixes (including the label boundary) and exact signed media paths.
pub(crate) const SIGNED_MEDIA: &[(&str, &str)] = &[
    #[cfg(feature = "youtube")]
    (YOUTUBE_CDN, "/videoplayback"),
];
