#[path = "amazon_music/mod.rs"]
mod amazon_music;
#[path = "anghami/mod.rs"]
mod anghami;
#[path = "audiomack/mod.rs"]
mod audiomack;
#[path = "bandcamp/mod.rs"]
mod bandcamp;
#[path = "boomplay/mod.rs"]
mod boomplay;
#[path = "deezer/mod.rs"]
mod deezer;
mod html;
mod index;
#[path = "jamendo/mod.rs"]
mod jamendo;
#[path = "jiosaavn/mod.rs"]
mod jiosaavn;
#[path = "kion_music/mod.rs"]
mod kion_music;
mod links;
#[path = "melon/mod.rs"]
mod melon;
#[path = "mixcloud/mod.rs"]
mod mixcloud;
#[path = "netease_cloud_music/mod.rs"]
mod netease_cloud_music;
#[path = "pandora/mod.rs"]
mod pandora;
#[path = "promodj/mod.rs"]
mod promodj;
mod provider;
#[path = "qobuz/mod.rs"]
mod qobuz;
#[path = "qq_music/mod.rs"]
mod qq_music;
#[path = "radio101/mod.rs"]
mod radio101;
#[path = "realmusic/mod.rs"]
mod realmusic;
#[path = "tidal/mod.rs"]
mod tidal;
#[path = "tophit/mod.rs"]
mod tophit;
#[path = "vk_music/mod.rs"]
mod vk_music;
#[path = "wink_music/mod.rs"]
mod wink_music;
#[path = "zvuk/mod.rs"]
mod zvuk;

#[cfg(test)]
#[path = "../../../tests/plugins/providers/services/fixture.rs"]
mod tests;

use super::{Call, CatalogItem, CatalogKind, CatalogPage, MusicProvider, ProviderRegistry, web};
use crate::core::Track;
use provider::Provider;
use reqwest::{Client, Url};

const INVALID: &str = "Некорректная ссылка на запись";
const INCOMPLETE: &str = "Сервис вернул неполные данные";
const UNAVAILABLE: &str = crate::core::FULL_TRACK_REQUIRED;

const SITES: &[Site] = &[
    amazon_music::SITE,
    anghami::SITE,
    audiomack::SITE,
    bandcamp::SITE,
    boomplay::SITE,
    deezer::SITE,
    jamendo::SITE,
    jiosaavn::SITE,
    kion_music::SITE,
    melon::SITE,
    mixcloud::SITE,
    netease_cloud_music::SITE,
    pandora::SITE,
    promodj::SITE,
    qobuz::SITE,
    qq_music::SITE,
    radio101::SITE,
    realmusic::SITE,
    tidal::SITE,
    tophit::SITE,
    vk_music::SITE,
    wink_music::SITE,
    zvuk::SITE,
];

pub(super) fn register(providers: &mut ProviderRegistry, client: &Client) -> Result<(), String> {
    for site in SITES {
        providers.register(Provider {
            site,
            client: client.clone(),
            results: index::Results::default(),
        })?;
    }
    Ok(())
}

struct Details {
    track: Track,
    audio: Option<Url>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Playback {
    Full,
    Subscription,
    Unavailable,
}

type List = fn(&Provider, Option<String>, usize, usize) -> Call<'_, Vec<Track>>;
type Load = fn(&Provider, Track, Url) -> Call<'_, Details>;
type Search = fn(&Provider, CatalogKind, String, usize, usize) -> Call<'_, Vec<CatalogItem>>;

struct Catalog {
    artists: bool,
    albums: bool,
    parse: fn(&Url) -> Option<(CatalogKind, String)>,
    search: Search,
    browse: fn(&Provider, CatalogItem, Url) -> Call<'_, CatalogPage>,
}

struct Playlists {
    parse: fn(&Url) -> Option<String>,
    load: fn(&Provider, String, Url) -> Call<'_, Vec<Track>>,
}

struct Site {
    id: &'static str,
    name: &'static str,
    host: &'static str,
    aliases: &'static [&'static str],
    parse: fn(&Url) -> Option<String>,
    accent: [u8; 3],
    icon: char,
    artwork: &'static [&'static str],
    playback: Playback,
    load: Load,
    list: Option<List>,
    search: bool,
    chart: bool,
    catalog: Option<&'static Catalog>,
    playlists: Option<&'static Playlists>,
}

impl Site {
    const fn new(
        id: &'static str,
        name: &'static str,
        host: &'static str,
        parse: fn(&Url) -> Option<String>,
        accent: [u8; 3],
    ) -> Self {
        Self {
            id,
            name,
            host,
            parse,
            accent,
            aliases: &[],
            icon: '\u{f001}',
            artwork: &[],
            playback: Playback::Unavailable,
            load: html::details,
            list: None,
            search: false,
            chart: false,
            catalog: None,
            playlists: None,
        }
    }
}
