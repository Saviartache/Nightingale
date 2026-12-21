use super::{Artwork, Bootstrap, Event, Handle, ResultKind, Source, Storage, Track, decode, key};
use image::{ImageEncoder, Rgba, RgbaImage, codecs::png::PngEncoder};
use std::sync::Arc;

#[cfg(feature = "desktop-test")]
impl Artwork {
    pub(in crate::app) fn set_test_preview(&mut self, track: &Track) {
        self.set_test_color(track, [255; 4]);
    }

    pub(in crate::app) fn set_test_color(&mut self, track: &Track, rgba: [u8; 4]) {
        let pixels = rgba.repeat(super::PREVIEW.pow(2) as usize);
        self.previews(vec![(key(track).to_owned(), Some(pixels))]);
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
    assert!(decode::image(b"invalid", false).is_none());
    let wide = RgbaImage::new(4097, 1);
    assert!(decode::image(&png(&wide), true).is_none());
}

#[test]
fn letterboxing_is_cropped_before_blurring_and_display() {
    let image = RgbaImage::from_fn(480, 360, |x, y| {
        if !(45..315).contains(&y) {
            Rgba([0, 0, 0, 255])
        } else if x < 240 {
            Rgba([255, 0, 0, 255])
        } else {
            Rgba([0, 0, 255, 255])
        }
    });
    let cover = decode::image(&png(&image), true).unwrap();
    assert_eq!(cover.preview.len(), 256);
    let pixels = cover.preview.as_chunks::<4>().0;
    assert!(pixels.iter().any(|p| p[0] > 0 && p[2] > 0));
    assert!(pixels.iter().all(|p| p[0].max(p[2]) > 100));
    let Some(Handle::Rgba { width, height, .. }) = cover.large else {
        panic!("missing current cover");
    };
    assert_eq!((width, height), (270, 270));
}

fn large(cover: &decode::Decoded) -> &[u8] {
    let Some(Handle::Rgba { width, pixels, .. }) = &cover.large else {
        panic!("missing current cover");
    };
    assert_eq!(*width, 256);
    pixels
}

#[test]
fn solid_frames_of_any_colour_are_trimmed_per_side() {
    // White top and left, grey bottom and right, noisy edges like a JPEG.
    let image = RgbaImage::from_fn(400, 400, |x, y| {
        let noise = ((x * 7 + y * 13) % 9) as u8;
        if y < 64 || x < 60 {
            Rgba([250 - noise, 250, 250, 255])
        } else if y >= 320 || x >= 316 {
            Rgba([90 + noise, 90, 90, 255])
        } else {
            Rgba([200, 20, 40, 255])
        }
    });
    let cover = decode::image(&png(&image), true).unwrap();
    let pixels = large(&cover).as_chunks::<4>().0;
    assert!(pixels.iter().all(|p| p == &[200, 20, 40, 255]));
}

#[test]
fn wide_backgrounds_keep_their_composition() {
    let image = RgbaImage::from_fn(256, 256, |x, y| {
        if (112..144).contains(&x) && (112..144).contains(&y) {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([0, 0, 0, 255])
        }
    });
    let cover = decode::image(&png(&image), true).unwrap();
    let pixels = large(&cover).as_chunks::<4>().0;
    assert_eq!(pixels[0], [0, 0, 0, 255]);
    assert_eq!(pixels[128 * 256 + 128], [255, 255, 255, 255]);
}

#[test]
fn accent_selects_a_vibrant_hue_and_follows_cover_replacement() {
    let track = Track {
        id: "local:song".into(),
        ..Track::default()
    };
    let name = key(&track).to_owned();
    let mut art = Artwork::default();
    assert_eq!(art.accent(&track), None);
    let mut preview = [118, 108, 95, 255].repeat(40);
    preview.extend([20, 160, 40, 255].repeat(12));
    preview.extend([255, 0, 0, 0].repeat(12));
    art.previews(vec![(name.clone(), Some(preview))]);
    let green = Some(uikit::Color::from_rgb(0.125, 1.0, 0.25));
    assert_eq!(art.accent(&track), green);
    art.loaded(name.clone(), None);
    assert_eq!(art.accent(&track), green);

    let image = RgbaImage::from_pixel(32, 32, Rgba([16, 8, 32, 255]));
    art.loaded(name, decode::image(&png(&image), true));
    let purple = art.accent(&track).unwrap();
    assert_eq!(purple.b, 1.0);
    assert!((purple.r - 0.5).abs() < 0.04 && (purple.g - 0.25).abs() < 0.04);
    art.clear();
    assert_eq!(art.accent(&track), None);
}

#[test]
fn neutral_covers_remain_monochrome_and_transparent_previews_have_no_accent() {
    let track = Track::default();
    let mut art = Artwork::default();
    for grey in [0, 96, 255] {
        let pixels = [grey, grey, grey, 255].repeat(64);
        art.previews(vec![(key(&track).to_owned(), Some(pixels))]);
        assert_eq!(art.accent(&track), Some(uikit::Color::WHITE));
    }
    let transparent = [255, 0, 0, 0].repeat(64);
    art.previews(vec![(key(&track).to_owned(), Some(transparent))]);
    assert_eq!(art.accent(&track), None);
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
    let preview = artwork.cache[&name].preview.clone().unwrap();
    assert_eq!(artwork.get(&track), Some(preview.clone()));
    artwork.loaded(name.clone(), None);
    assert_eq!(artwork.get(&track), Some(preview.clone()));
    let data = png(&RgbaImage::new(180, 180));
    artwork.loaded(name, decode::image(&data, true));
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
    storage.ensure_dir("artwork").unwrap();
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
