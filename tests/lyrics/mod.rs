use super::{page, search::Query, search_url};
use serde_json::{Value, json};

fn hit(title: &str, artist: &str, slug: &str) -> Value {
    json!({"type": "song", "result": {
        "title": title, "primary_artist": {"name": artist}, "lyrics_state": "complete",
        "url": format!("https://genius.com/{slug}-lyrics")
    }})
}

fn results(hits: Vec<Value>) -> String {
    json!({"response":{"sections":[{"type":"song", "hits":hits}]}}).to_string()
}

#[test]
fn search_trims_noise_preserves_versions_and_encodes_one_query() {
    let url = search_url(
        "R&B + You (feat. Guest) [Official Music Video]",
        "M&M - Topic",
    )
    .unwrap();
    assert_eq!(
        url.as_str(),
        "https://genius.com/search?q=M%26M+R%26B+%2B+You"
    );
    let url = search_url("День (Remix) - 2025 Remaster", "Я").unwrap();
    assert!(url.as_str().contains("Remix"));
    assert!(!url.as_str().contains("Remaster"));
    assert!(!url.as_str().contains("2025"));
}

#[test]
fn collaborations_can_be_searched_by_lead_artist_without_losing_the_match_rules() {
    let query = Query::new("Ёжик", "Кино feat. Маяк").unwrap();
    let urls: Vec<_> = query
        .searches()
        .map(|url| url.query_pairs().next().unwrap().1.into_owned())
        .collect();
    assert_eq!(urls, ["Кино feat. Маяк Ёжик", "Кино Ёжик"]);
    assert_eq!(Query::new("Stars", "A").unwrap().searches().count(), 1);
    assert_eq!(Query::new("Stars", "").unwrap().searches().count(), 1);
}

#[test]
fn search_rejects_private_or_unusable_metadata() {
    for title in [
        "",
        "  ",
        "---",
        "https://example.org/song?token=secret",
        "file:///Users/name/file.mp3",
        "/Users/name/file.mp3",
        r"C:\Music\song.mp3",
        "token=abc123",
        "Bearer Private-Token",
        "C:/Downloads/Track.mp3",
        "https%3A%2F%2Fexample.org",
        "a\nb",
        &"x".repeat(1500),
    ] {
        assert!(search_url(title, "Performer").is_none());
    }
    assert!(search_url("Track", "https://example.org/").is_none());
    assert!(search_url("Track", "AC/DC").is_some());
    assert!(search_url("2 + 2 = 5", "Radiohead").is_some());
}

#[test]
fn prefers_the_original_by_artist_over_covers_translations_and_versions() {
    let query = Query::new("Ёжик (официальный клип)", "Кино feat. Маяк").unwrap();
    let data = results(vec![
        hit("Ёжик", "Маяк", "cover"),
        hit("Ежик", "Genius Romanizations", "translation"),
        hit("Ежик (Live)", "Кино", "live"),
        hit("Ежик (Remix)", "Кино", "remix"),
        hit("Ежик (Hedgehog)", "Кино (Kino)", "best"),
    ]);
    let chosen = query.best(&data).unwrap().unwrap();
    assert_eq!(chosen.url, "https://genius.com/best-lyrics");
    assert_eq!(chosen.artist, "Кино (Kino)");
    assert_eq!(chosen.title, "Ежик (Hedgehog)");
    let query = Query::new("Ежик (Remix)", "Кино").unwrap();
    assert_eq!(
        query.best(&data).unwrap().unwrap().url,
        "https://genius.com/remix-lyrics"
    );
}

#[test]
fn exact_match_beats_a_typo_and_a_missing_artist_must_be_unambiguous() {
    let data = results(vec![
        hit("Starlight", "A", "first"),
        hit("Startlight", "A", "second"),
        hit("Starlight", "B", "third"),
    ]);
    for (title, slug) in [("Starliht", "first"), ("Startlight", "second")] {
        let query = Query::new(title, "A").unwrap();
        assert_eq!(
            query.best(&data).unwrap().unwrap().url,
            format!("https://genius.com/{slug}-lyrics")
        );
    }
    for (title, artist) in [("Starlight", ""), ("Starlight", "C"), ("Starliht", "")] {
        assert!(
            Query::new(title, artist)
                .unwrap()
                .best(&data)
                .unwrap()
                .is_none()
        );
    }
}

#[test]
fn rejects_unknown_pages_hosts_and_non_lyrics() {
    let query = Query::new("Night", "Band").unwrap();
    let mut hits = Vec::new();
    for url in [
        "https://genius.com.evil.example/title-lyrics",
        "https://genius.com@evil.example/title-lyrics",
        "http://genius.com/title-lyrics",
        "https://genius.com/title-lyrics?redirect=example.org",
        "https://genius.com:1234/title-lyrics",
        "https://genius.com/api/title-lyrics",
        "https://genius.com/artist",
    ] {
        let mut row = hit("Night", "Band", "song");
        row["result"]["url"] = url.into();
        hits.push(row);
    }
    let mut instrumental = hit("Night", "Band", "instrumental");
    instrumental["result"]["instrumental"] = true.into();
    hits.push(instrumental);
    let mut missing = hit("Night", "Band", "missing");
    missing["result"]["lyrics_state"] = "unreleased".into();
    hits.push(missing);
    assert!(query.best(&results(hits)).unwrap().is_none());
    assert!(query.best("{}").is_err());
    assert!(query.best("not json").is_err());
}

#[test]
fn collects_all_verses_and_suppresses_embedded_ui() {
    let html = r#"<script>var x = 1 < 3;</script><h1>Title</h1>
      <div class="Lyrics" data-lyrics-container="true"><div class="LyricsHeader__Thing">
      Contributors <span>123</span></div>[Куплет 1]<br><a href="/abc"><b>Раз</b> &amp; два</a><br />
      <span data-exclude-from-selection="true">Buy tickets <i>now</i></span>
      Друг&#x2019;друга&nbsp; &#39;!</div><aside>Advertisements</aside>
      <div data-lyrics-container='true'>[Припев]<br/>Конец<script>alert()</script>
      <span aria-hidden="true">Misc</span></div>Embed"#;
    assert_eq!(
        page::extract(html).unwrap(),
        "[Куплет 1]\nРаз & два\nДруг’друга  '!\n\n[Припев]\nКонец"
    );
}

#[test]
fn ignores_script_references_and_duplicate_containers_and_decodes_entities_once() {
    let html = format!(
        r#"<script>{} 'data-lyrics-container'</script>
        <div data-lyrics-container="false">Background</div>
        <div data-lyrics-container="true">Line &quot;one&quot; &amp;amp;<br>
        <div data-lyrics-container="true">Two &lt;b&gt;</div>
        <button>Copy lyrics</button><span data-exclude-from-selection="true">Ignore</span></div>"#,
        " ".repeat(5000)
    );
    assert_eq!(page::extract(&html).unwrap(), "Line \"one\" &amp;\nTwo <b>");
}

#[test]
fn rejects_empty_incomplete_and_oversized_lyrics() {
    for html in [
        "<div>empty</div>",
        "<div data-lyrics-container=\"true\"><br></div>",
        "<div data-lyrics-container=\"true\">unfinished",
        &format!(
            "<div data-lyrics-container=\"true\">{}</div>",
            "x".repeat(65537)
        ),
        &format!(
            "<div data-lyrics-container=\"true\">{}</div>",
            "x<br>".repeat(1501)
        ),
    ] {
        assert!(page::extract(html).is_none());
    }
}
