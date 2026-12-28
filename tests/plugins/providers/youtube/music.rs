use super::*;

fn row(title: &str, artist: &str, id: &str) -> Value {
    let columns = [title, artist].map(|name| {
        json!({"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":name}]}}})
    });
    json!({"musicResponsiveListItemRenderer":{
        "navigationEndpoint":{"browseEndpoint":{"browseId":id}},
        "playlistItemData":{"videoId":id},
        "flexColumns":columns,
        "fixedColumns":[{"musicResponsiveListItemFixedColumnRenderer":{
            "text":{"runs":[{"text":"3:07"}]}
        }}]
    }})
}

#[test]
fn search_filters_by_stable_ids_and_rejects_profile_results() {
    let artist = row("Группа", "1 млн", "UCr_iyUANcn9OX_yy9piYoLw");
    let album = row("Альбом", "Группа • 2026", "MPREb_yXhSI4FCUo6");
    let hit = search::parse(&artist, CatalogKind::Artist).unwrap();
    assert_eq!(hit.title, "Группа");
    assert_eq!(hit.id, "UCr_iyUANcn9OX_yy9piYoLw");
    assert!(search::parse(&artist, CatalogKind::Album).is_none());
    assert!(search::parse(&album, CatalogKind::Artist).is_none());
    let hit = search::parse(&album, CatalogKind::Album).unwrap();
    assert_eq!(hit.title, "Альбом");
    assert_eq!(hit.subtitle, "Группа • 2026");
    assert_eq!(hit.year, Some(2026));
    let undated = row("Альбом", "Альбом • Группа", "MPREb_yXhSI4FCUo6");
    let hit = search::parse(&undated, CatalogKind::Album).unwrap();
    assert_eq!(hit.year, None);
    let mut profile = artist;
    let endpoint = &mut profile["musicResponsiveListItemRenderer"]["navigationEndpoint"];
    endpoint["browseEndpoint"]["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]
        ["pageType"] = "MUSIC_PAGE_TYPE_USER_CHANNEL".into();
    assert!(search::parse(&profile, CatalogKind::Artist).is_none());
}

#[test]
fn rejects_unknown_malformed_or_repeated_continuations() {
    let mut cursors = Cursors::default();
    let shelf =
        |token: &str| json!({"continuations":[{"nextContinuationData":{"continuation":token}}]});
    assert_eq!(
        cursors.next(&shelf("test")).unwrap().as_deref(),
        Some("test")
    );
    for bad in [
        shelf("test"),
        shelf(""),
        shelf("a\nb"),
        shelf(&"x".repeat(8193)),
        json!({"continuations":[{"unknown":true}]}),
    ] {
        assert!(cursors.next(&bad).is_err());
    }
}

fn release(id: &str) -> Value {
    json!({"musicTwoRowItemRenderer":{
        "title":{"runs":[{"text":"Альбом"}]},
        "subtitle":{"runs":[{"text":"2026"}]},
        "navigationEndpoint":{"browseEndpoint":{"browseId":id}}
    }})
}

#[tokio::test]
async fn artist_retains_only_distinct_releases_and_includes_top_tracks() {
    let card = release("MPREb_yXhSI4FCUo6");
    let other = release("UCq19-LqvG35A-30oyAiPiqA");
    let sections = json!([
        {"musicShelfRenderer":{"contents":[row("Песня", "Группа", "abcDEF_J-12")]}},
        {"musicCarouselShelfRenderer":{"contents":[card, card]}},
        {"musicCarouselShelfRenderer":{"contents":[other]}}
    ]);
    let data = json!({
        "header":{"musicImmersiveHeaderRenderer":{"title":{"runs":[{"text":"Группа"}]}}},
        "contents":{"singleColumnBrowseResultsRenderer":{"tabs":[{
            "tabRenderer":{"content":{"sectionListRenderer":{"contents":sections}}}
        }]}}
    });
    let page = artist::read(&Client::new(), data).await.unwrap();
    assert_eq!(page.title, "Группа");
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id, "MPREb_yXhSI4FCUo6");
    assert_eq!(page.tracks[0].title, "Песня");
}

fn album_data(rows: Vec<Value>) -> Value {
    let head = json!({"musicResponsiveHeaderRenderer":{
        "title":{"runs":[{"text":"Альбом"}]},
        "straplineTextOne":{"runs":[{"text":"Группа"}]},
        "secondSubtitle":{"runs":[{"text":"2 трека"}]}
    }});
    json!({"contents":{"twoColumnBrowseResultsRenderer":{
        "tabs":[{"tabRenderer":{"content":{"sectionListRenderer":{"contents":[head]}}}}],
        "secondaryContents":{"sectionListRenderer":{"contents":[
            {"musicShelfRenderer":{"contents":rows}},
            {"musicCarouselShelfRenderer":{"contents":[release("MPREb_yXhSI4FCUo6")]}}
        ]}}
    }}})
}

#[tokio::test]
async fn album_preserves_order_credits_and_repeats_and_rejects_partial_results() {
    let first = row("Первая", "", "abcdefghijk");
    let second = row("Вторая", "Дуэт", "AbC_9-Fxy78");
    let data = album_data(vec![first.clone(), second.clone()]);
    let client = Client::new();
    let page = album::read(&client, data).await.unwrap();
    assert_eq!(page.title, "Альбом");
    assert_eq!(page.subtitle, "Группа");
    assert_eq!(page.tracks.len(), 2);
    assert_eq!(page.tracks[0].id, "youtube:abcdefghijk");
    assert_eq!(page.tracks[0].artist, "Группа");
    assert_eq!(page.tracks[1].artist, "Дуэт");
    assert_eq!(page.tracks[1].album, "Альбом");
    assert_eq!(page.tracks[1].duration_ms, 187_000);
    let data = album_data(vec![first.clone(), first.clone()]);
    let repeats = album::read(&client, data).await.unwrap();
    assert_eq!(repeats.tracks[0], repeats.tracks[1]);
    let mut unavailable = second;
    unavailable["musicResponsiveListItemRenderer"]["isPlayable"] = false.into();
    for rows in [
        vec![first.clone()],
        vec![first.clone(), unavailable],
        vec![first.clone(), row("X", "", "bad-id")],
        vec![first; 501],
    ] {
        assert!(album::read(&client, album_data(rows)).await.is_err());
    }
}
