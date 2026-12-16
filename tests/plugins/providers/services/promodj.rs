use super::*;
use crate::plugins::providers::services::tests::provider;

const SONG: &str = r#"
    <meta property="og:url" content="https://promodj.com/band/tracks/777/Hello" />
    <meta property="og:title" content="Band - Hello" />
    <meta property="og:video:duration" content="148" />
    <meta name="twitter:player:stream" content="https://promodj.com/prelisten/777/Hello.mp3" />
    <a href="https://promodj.com/download/778/Title.mp3">MP3, 320 Кбит</a>
    <a href="https://cdn.invalid/source/777/Title.wav">WAV, 2048 Кбит</a>
    <a href="https://promodj.com/source/777/Title.wav?query=1">WAV, 2048 Кбит</a>
    <a href="https://promodj.com/download/777/Title.mp3">WAV, 2048 Кбит</a>
    <a href="https://promodj.com/source/777/folder%2FTitle.wav">WAV, 2048 Кбит</a>"#;

#[test]
fn only_the_requested_full_public_file_is_playable() {
    let p = provider(&SITE);
    let track = SITE.track("band:tracks:777:Hello".into());
    assert!(details(&p, track.clone(), SONG).is_err());
    let html = format!(
        r#"{SONG}
        <a href="https://promodj.com/download/777/Hello.mp3">MP3, 320 Кбит</a>
        <a href="https://promodj.com/source/777/Hello%20%28promodj.com%29.wav">
            WAV, 2823 Кбит
        </a>
        <a href="https://promodj.com/download/777/Hello.mp3">MP3, 320 Кбит</a>"#
    );
    let (meta, files) = details(&p, track.clone(), &html).unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(meta.quality, "2823 кбит/с");
    assert_eq!(meta.format, "wav");
    assert_eq!(meta.duration_ms, 148_000);
    assert_eq!(files[1].format, "mp3");
    assert_eq!(files[1].quality(), "320 кбит/с");
    assert!(details(&p, track, &html.replace("tracks/777", "tracks/778")).is_err());
}
