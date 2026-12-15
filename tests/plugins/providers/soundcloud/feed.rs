use super::super::page::Page;
use super::{enclosure, media_url};
use serde_json::{Value, json};

const ID: &str = "ocsradio/episode04";
const TRACK: u64 = 2437408260;
const URN: &str = "soundcloud:tracks:2437408260";
const AUDIO: &str = "https://feeds.soundcloud.com/stream/2437408260-ocsradio-episode04.mp3";
const ITEM: &str = r#"<item>
    <guid isPermaLink="false">tag:soundcloud,2010:tracks/2437408260</guid>
    <link>https://soundcloud.com/ocsradio/episode04</link>
    <enclosure type="audio/mpeg" url="https://feeds.soundcloud.com/stream/2437408260-ocsradio-episode04.mp3" length="63681204"/>
</item>"#;

fn track() -> Value {
    json!({
        "kind": "track", "urn": URN, "user": "soundcloud:users:1681861550",
        "permalink_url": "https://soundcloud.com/ocsradio/episode04",
        "public": true, "sharing": "public", "streamable": true,
        "policy": "MONETIZE", "state": "finished", "full_duration": 3980000,
        "duration": 3979000
    })
}

fn page(urn: &str, data: Value) -> Page {
    let json = json!({ "props": { "pageProps": {
        "trackUrn": urn,
        "initialStoreState": { "entities": {
            "tracks": { (urn): { "data": data } }, "users": {}
        } }
    } } });
    Page::parse(&format!(r#"<script id="__NEXT_DATA__">{json}</script>"#)).unwrap()
}

fn rss(items: &str) -> String {
    format!("<rss><channel>{items}</channel></rss>")
}

#[test]
fn media_preserves_track_identity_and_prefers_full_duration() {
    let media = page(URN, track()).media(ID).unwrap();
    assert_eq!(media.track, TRACK);
    assert_eq!(media.user, 1681861550);
    assert_eq!(media.duration_ms, 3980000);
    let mut allowed = track();
    allowed["policy"] = json!("ALLOW");
    allowed["full_duration"] = Value::Null;
    assert_eq!(page(URN, allowed).media(ID).unwrap().duration_ms, 3979000);
}

#[test]
fn media_rejects_noncanonical_urns_and_unavailable_tracks() {
    assert!(page(URN, track()).media("ocsradio/episode02").is_err());
    for (field, value) in [
        ("public", json!(false)),
        ("sharing", json!("private")),
        ("streamable", json!(false)),
        ("state", json!("processing")),
        ("policy", json!("SNIP")),
        ("policy", json!("BLOCK")),
        ("policy", Value::Null),
        ("urn", json!("soundcloud:tracks:99")),
        ("user", json!("soundcloud:users:01")),
        ("user", json!("soundcloud:users:+1")),
        ("user", json!("soundcloud:tracks:1")),
        (
            "permalink_url",
            json!("https://example.org/ocsradio/episode04"),
        ),
    ] {
        let mut data = track();
        data[field] = value;
        assert!(page(URN, data).media(ID).is_err(), "{field}");
    }
    for urn in [
        "soundcloud:tracks:0",
        "soundcloud:tracks:01",
        "soundcloud:tracks:0001",
        "soundcloud:tracks:18446744073709551616",
        "soundcloud:tracks:1/2",
    ] {
        let mut data = track();
        data["urn"] = json!(urn);
        assert!(page(urn, data).media(ID).is_err());
    }
}

#[test]
fn rss_matches_the_exact_published_item_or_returns_none() {
    let other = ITEM
        .replace("2437408260", "2359921439")
        .replace("episode04", "episode03");
    let xml = rss(&format!("{other}{ITEM}"));
    assert_eq!(enclosure(&xml, TRACK, ID).unwrap().as_deref(), Some(AUDIO));
    for items in [
        "",
        other.as_str(),
        "<item><description>no enclosure</description></item>",
    ] {
        assert_eq!(enclosure(&rss(items), TRACK, ID).unwrap(), None);
    }
}

#[test]
fn rss_never_uses_an_unrelated_or_embedded_url() {
    for item in [
        ITEM.replace(AUDIO, "https://example.org/song.mp3"),
        ITEM.replace("stream/2437408260-", "stream/2437408261-"),
        ITEM.replace("episode04.mp3", "episode04.mp3?tracking=bad"),
        ITEM.replace("audio/mpeg", "text/html"),
        ITEM.replace("tracks/2437408260", "tracks/2437408261"),
        ITEM.replace("/ocsradio/episode04", "/ocsradio/episode03"),
        ITEM.replace(
            "<enclosure",
            r#"<alt:enclosure xmlns:alt="https://example.org""#,
        ),
        format!("<description><![CDATA[{ITEM}]]></description>"),
        ITEM.replace("<item>", "<item><enclosure url=\"https://example.org\"/>"),
    ] {
        assert!(!matches!(enclosure(&rss(&item), TRACK, ID), Ok(Some(_))));
    }
    assert!(enclosure("<rss><channel>", TRACK, ID).is_err());
    assert!(enclosure(&format!("<!DOCTYPE rss>{}", rss(ITEM)), TRACK, ID).is_err());
}

#[test]
fn rss_accepts_the_last_episode_of_a_full_feed_and_bounds_xml_nodes() {
    let other = ITEM.replace("2437408260", "2359921439");
    let full = rss(&format!("{}{ITEM}", other.repeat(499)));
    assert_eq!(enclosure(&full, TRACK, ID).unwrap().as_deref(), Some(AUDIO));
    let oversized = rss(&"<x/>".repeat(40_001));
    assert!(enclosure(&oversized, TRACK, ID).is_err());
}

#[test]
fn media_redirect_is_limited_to_the_signed_mp3_cdn() {
    let valid = "https://cf-media.sndcdn.com/Xhd5KcWT9AkX.128.mp3?Expires=1";
    assert_eq!(media_url(valid).unwrap(), valid);
    for invalid in [
        "https://cf-media.sndcdn.com.evil.example/Xhd5KcWT9AkX.128.mp3?Expires=1",
        "http://cf-media.sndcdn.com/Xhd5KcWT9AkX.128.mp3?Expires=1",
        "https://u@cf-media.sndcdn.com/Xhd5KcWT9AkX.128.mp3?Expires=1",
        "https://cf-media.sndcdn.com/Xhd5KcWT9AkX.128.mp3",
        "https://cf-media.sndcdn.com/other/Xhd5KcWT9AkX.128.mp3?Expires=1",
        "https://cf-media.sndcdn.com/Xhd5KcWT9AkX.128.mp3?Expires=1#fragment",
    ] {
        assert!(media_url(invalid).is_err());
    }
}
