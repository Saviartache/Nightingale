use std::fs::File;
use std::io::{Cursor, Write};

use image::{ImageFormat, ImageReader};
use lofty::file::FileType;
use lofty::picture::PictureType;
use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;

use super::ImportResult;
use crate::core::Track;
use crate::storage::{Storage, hex};

pub(super) fn populate(storage: &Storage, file: &mut File, track: &mut Track) -> ImportResult<()> {
    let audio = lofty::read_from(file)?;
    let format = match audio.file_type() {
        FileType::Mpeg => "mp3",
        FileType::Flac => "flac",
        FileType::Vorbis => "ogg",
        FileType::Mp4 => "m4a",
        FileType::Wav => "wav",
        FileType::Aiff => "aiff",
        _ => return Err("Неподдерживаемый формат аудио".into()),
    };
    if !track.format.is_empty() && !track.format.eq_ignore_ascii_case(format) {
        return Err("Формат файла отличается от заявленного".into());
    }
    track.format = format.into();
    let props = audio.properties();
    if props.is_empty() {
        return Err("Нет аудиоданных".into());
    }
    if !props.duration().is_zero() {
        track.duration_ms = u64::try_from(props.duration().as_millis())?;
    }
    if track.quality.is_empty() {
        let bitrate = props.audio_bitrate().filter(|&value| value != 0);
        let sample_rate = props.sample_rate().filter(|&value| value != 0);
        track.quality = match (bitrate, sample_rate) {
            (Some(kbps), Some(hz)) => format!("{kbps} кбит/с · {hz} Гц"),
            (Some(kbps), None) => format!("{kbps} кбит/с"),
            (None, Some(hz)) => format!("{hz} Гц"),
            (None, None) => String::new(),
        };
    }
    let Some(tag) = audio.primary_tag().or_else(|| audio.first_tag()) else {
        return Ok(());
    };
    let default_title = track.provider == crate::config::DIRECT_LINK
        && track
            .source_id
            .rsplit('/')
            .next()
            .and_then(|name| name.rsplit_once('.'))
            .is_some_and(|(stem, _)| stem == track.title);
    if (track.title.is_empty() || default_title)
        && let Some(title) = tag.title().filter(|title| !title.trim().is_empty())
    {
        track.title = title.into_owned();
    }
    if track.artist.is_empty() {
        track.artist = tag.artist().unwrap_or_default().into_owned();
    }
    if track.album.is_empty() {
        track.album = tag.album().unwrap_or_default().into_owned();
    }
    if let Some(picture) = tag
        .get_picture_type(PictureType::CoverFront)
        .or_else(|| tag.pictures().first())
        && let Some(path) = cover(storage, picture.data())?
    {
        track.artwork = Some(path);
    }
    Ok(())
}

fn cover(storage: &Storage, bytes: &[u8]) -> ImportResult<Option<String>> {
    if bytes.len() > 8 * 1024 * 1024 {
        return Ok(None);
    }
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let extension = match reader.format() {
        Some(ImageFormat::Jpeg) => "jpg",
        Some(ImageFormat::Png) => "png",
        Some(ImageFormat::WebP) => "webp",
        _ => return Ok(None),
    };
    if !matches!(reader.into_dimensions(), Ok((1..=4096, 1..=4096))) {
        return Ok(None);
    }
    let digest = hex(&Sha256::digest(bytes));
    let relative = format!("artwork/{digest}.{extension}");
    let target = storage.resolve(&relative)?;
    if !target.try_exists()? {
        let mut temp = NamedTempFile::new_in(storage.ensure_dir("artwork")?)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(target)?;
    }
    Ok(Some(relative))
}
