use super::{Artwork, Bootstrap, Event, Handle, ResultKind, Source, Storage, Track, decode, key};
use image::{ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use std::sync::Arc;

#[cfg(feature = "desktop-test")]
impl Artwork {
    pub(in crate::app) fn set_test_preview(&mut self, track: &Track) {
        self.previews(vec![(key(track).to_owned(), Some(vec![255; 256]))]);
    }
}

fn png(image: &RgbaImage) -> Vec<u8> {
    let mut data = Vec::new();
    PngEncoder::new(&mut data)
        .write_image(
            image,
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    data
}

#[test]
fn malformed_artwork_does_not_reach_the_renderer() {
    assert!(decode::image(b"invalid", false, false).is_none());
    let wide = RgbaImage::new(4097, 1);
    assert!(decode::image(&png(&wide), true, false).is_none());
}

#[test]
fn remote_letterboxing_is_cropped_before_blurring_and_display() {
    let image = RgbaImage::from_fn(480, 360, |x, y| {
        if !(45..315).contains(&y) {
            Rgba([0, 0, 0, 255])
        } else if x < 240 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let cover = decode::image(&png(&image), true, true).unwrap();
    assert_eq!(cover.preview.len(), 256);
    let pixels = cover.preview.as_chunks::<4>().0;
    assert!(pixels.iter().any(|p| p[0] > 0 && p[2] > 0));
    assert!(pixels.iter().all(|p| p[0].max(p[2]) > 100));
    let Some(Handle::Rgba { width, height, .. }) = cover.large else {
        panic!("missing current cover");
    };
    assert_eq!((width, height), (270, 270));
}

#[test]
fn preview_stays_visible_when_the_original_is_offline() {
    let track = Track {
        id: "youtube:abcdefghijk".into(),
        ..Track::default()
    };
    let mut artwork = Artwork::default();
    let name = key(&track).to_owned();
    artwork.previews(vec![(name.clone(), Some(vec![40; 256]))]);
    let preview = artwork.preview(&track).unwrap();
    assert_eq!(artwork.get(&track), Some(preview.clone()));
    artwork.loaded(name.clone(), None);
    assert_eq!(artwork.get(&track), Some(preview.clone()));
    let data = png(&RgbaImage::new(180, 180));
    artwork.loaded(name, decode::image(&data, true, false));
    assert_ne!(artwork.get(&track), Some(preview));
    assert!(matches!(
        artwork.get(&track),
        Some(Handle::Rgba { width: 180, .. })
    ));
    assert!(matches!(
        artwork.thumbnail(&track),
        Some(Handle::Rgba { width: 128, .. })
    ));
    let attached = Track {
        artwork: Some("artwork/local.png".into()),
        ..track
    };
    assert!(artwork.get(&attached).is_none());
}

#[tokio::test]
async fn visible_rows_request_previews_before_images_and_cancel_obsolete_jobs() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    let tracks: Vec<_> = (0..30)
        .map(|n| Track {
            id: format!("local:{n}"),
            provider: "local".into(),
            artwork: Some(format!("artwork/{n:064x}.png")),
            ..Track::default()
        })
        .collect();
    let current = tracks.last().unwrap().clone();
    model.player.queue.push(current.clone());
    model.catalog.tracks = tracks;
    model.catalog.visible = 5;
    assert_eq!(model.load_art().units(), 1);
    assert!(model.artwork.pending.is_empty());
    let previews = model.rows()[model.range()]
        .iter()
        .chain([&current])
        .map(|t| (key(t).to_owned(), Some(vec![12; 256])))
        .collect();
    let ticket = model.artwork.lookup.as_ref().unwrap().ticket;
    let work = model.artwork_loaded(Event {
        ticket,
        result: ResultKind::Previews(previews),
    });
    assert_eq!(work.units(), 3);
    assert!(model.artwork.pending[key(&current)].large);
    assert!(model.artwork.get(&current).is_some());
    assert!(model.artwork.get(&model.catalog.tracks[0]).is_some());
    model.catalog.first = 18;
    let _next = model.load_art();
    assert_eq!(model.artwork.pending.len(), 1);
    assert!(model.artwork.pending.contains_key(key(&current)));
    model.artwork.clear();
    assert!(model.artwork.get(&current).is_none());
}

#[cfg(feature = "soundcloud")]
#[tokio::test]
async fn album_cover_is_available_when_the_restored_queue_lacks_its_url() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let boot = Bootstrap::isolated(storage).unwrap();
    let (mut model, _) = Arc::new(boot).start().unwrap();
    let current = Track {
        id: "soundcloud:artist/song".into(),
        provider: "soundcloud".into(),
        source_id: "artist/song".into(),
        ..Track::default()
    };
    model.player.queue.push(current.clone());
    model.catalog.tracks = vec![Track {
        artwork: Some("https://i1.sndcdn.com/artworks-song-t500x500.png".into()),
        ..current.clone()
    }];
    model.catalog.visible = 5;
    assert_eq!(model.load_art().units(), 1);
    let ticket = model.artwork.lookup.as_ref().unwrap().ticket;
    let work = model.artwork_loaded(Event {
        ticket,
        result: ResultKind::Previews(vec![(current.id.clone(), None)]),
    });
    assert_eq!(work.units(), 1);
    assert!(model.artwork.pending[key(&current)].large);
}

#[tokio::test]
async fn embedded_artwork_is_loaded_from_the_media_directory_only() {
    let temp = tempfile::tempdir().unwrap();
    let storage = Storage::at(temp.path().join("store")).unwrap();
    let client = reqwest::Client::new();
    let data = png(&RgbaImage::new(512, 512));
    let path = format!("artwork/{}.png", "e".repeat(64));
    std::fs::write(storage.resolve(&path).unwrap(), &data).unwrap();
    let image = Source::File(path)
        .read(storage.clone(), client.clone(), false)
        .await
        .unwrap();
    assert!(image.large.is_none());
    assert!(matches!(image.icon, Handle::Rgba { width: 128, .. }));
    let invalid = Source::File("artwork/../bad.png".into());
    assert!(invalid.read(storage, client, true).await.is_none());
}
