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
    "youtube.googleapis.com",
    #[cfg(feature = "youtube")]
    "oauth2.googleapis.com",
    #[cfg(feature = "youtube")]
    "i.ytimg.com",
    #[cfg(all(feature = "youtube", feature = "desktop"))]
    "ffmpeg.org",
    #[cfg(all(feature = "youtube", feature = "desktop"))]
    "ffmpeg.martin-riedl.de",
    #[cfg(all(feature = "youtube", feature = "desktop"))]
    "api.github.com",
    #[cfg(all(feature = "youtube", feature = "desktop"))]
    "github.com",
    #[cfg(all(feature = "youtube", feature = "desktop"))]
    "release-assets.githubusercontent.com",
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
