#[cfg(feature = "youtube")]
const YOUTUBE_CDN: &str = ".googlevideo.com";

/// Exact public hosts eligible for the system tunnel's RFC 2544 address range.
pub(crate) const TUNNEL_HOSTS: &[&str] = &[
    "upload.wikimedia.org",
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
