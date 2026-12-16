use super::*;
use crate::plugins::providers::services::tests::provider;

#[test]
fn playback_selects_the_requested_song_and_never_saves_the_stream() {
    let p = provider(&SITE);
    let key = "test-band/track/song";
    let url = SITE.url(key).unwrap();
    let audio = "https://t4.bcbits.com/stream/0123456789abcdef0123456789abcdef/mp3-128/7?ts=1";
    let mut data = json!({
        "artist":"Artist", "current":{"id":7, "type":"track"},
        "trackinfo":[
            {"track_id":5, "title_link":"/track/other", "title":"Other"},
            {"track_id":7, "title_link":"/track/song", "title":"Song", "duration":93.125,
             "file":{"mp3-128":audio}}
        ]
    });
    let read = |value: &Value| details(&p, SITE.track(key.into()), &url, value);
    let result = read(&data).unwrap();
    assert_eq!(result.audio.unwrap().as_str(), audio);
    assert_eq!(result.track.title, "Song");
    assert_eq!(result.track.duration_ms, 93125);
    assert_eq!(p.bookmark(&result.track).source_id, key);
    for bad in [
        audio.replace("/7?", "/5?"),
        audio.replace("t4.bcbits.com", "cdn.example.com"),
        audio.replace("?ts=1", ""),
    ] {
        data["trackinfo"][1]["file"]["mp3-128"] = bad.into();
        assert!(read(&data).unwrap().audio.is_none());
    }
    data["current"]["id"] = 5.into();
    assert!(read(&data).is_none());
}

#[test]
fn discover_uses_the_featured_track_not_the_release_and_omits_disabled_audio() {
    let p = provider(&SITE);
    let mut data = json!({
        "itemUrl":"https://artist.bandcamp.com/album/album",
        "playerData":{
            "id":12,"title":"Track","artistName":"Band","duration":195.0,
            "album":{"title":"Album"},"url":"https://artist.bandcamp.com/track/title",
            "streamUrl":"https://t4.bcbits.com/stream/0123456789abcdef0123456789abcdef/mp3-128/12?ts=1",
            "isStreamingDisabled": false
        }
    });
    let track = discover::featured(&p, &data).unwrap();
    assert_eq!(track.id, "bandcamp:artist/track/title");
    assert_eq!(track.album, "Album");
    assert_eq!(track.duration_ms, 195_000);
    data["playerData"]["id"] = 20.into();
    assert!(discover::featured(&p, &data).is_none());
    data["playerData"]["id"] = 12.into();
    data["playerData"]["isStreamingDisabled"] = true.into();
    assert!(discover::featured(&p, &data).is_none());
}

#[test]
fn search_rejects_another_site_and_unrelated_entities() {
    let p = provider(&SITE);
    let mut data = json!({
        "type":"t", "item_url_path":"https://artist.bandcamp.com/track/song?ref=1",
        "name":"Song", "band_name":"Band", "album_name":"Album"
    });
    assert_eq!(hit(&p, &data).unwrap().id, "bandcamp:artist/track/song");
    data["type"] = "a".into();
    assert!(hit(&p, &data).is_none());
    data["type"] = "t".into();
    data["item_url_path"] = "https://other.invalid/track/song".into();
    assert!(hit(&p, &data).is_none());
}
