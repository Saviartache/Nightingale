#[cfg(feature = "youtube")]
const YOUTUBE_CDN: &str = ".googlevideo.com";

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
    #[cfg(feature = "yandex")]
    "api.music.yandex.net",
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
    #[cfg(feature = "youtube")]
    YOUTUBE_CDN,
];

/// Trusted CDN suffixes (including the label boundary) and exact signed media paths.
pub(crate) const SIGNED_MEDIA: &[(&str, &str)] = &[
    #[cfg(feature = "youtube")]
    (YOUTUBE_CDN, "/videoplayback"),
];
