use super::access::Answer;
use librespot_core::{Error, FileId, Session, SpotifyId, SpotifyUri, error::ErrorKind};
use librespot_metadata::audio::{AudioFileFormat, AudioFiles, AudioItem};
use std::time::Duration;
use tokio::time::timeout;

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify/key.rs"]
mod tests;

const PATIENCE: Duration = Duration::from_secs(6);
// The order in which librespot picks a file at Bitrate320.
const FORMATS: [AudioFileFormat; 7] = [
    AudioFileFormat::OGG_VORBIS_320,
    AudioFileFormat::MP3_320,
    AudioFileFormat::MP3_256,
    AudioFileFormat::OGG_VORBIS_160,
    AudioFileFormat::MP3_160,
    AudioFileFormat::OGG_VORBIS_96,
    AudioFileFormat::MP3_96,
];

/// The recording and file that librespot would play for this track.
#[derive(Clone, Copy)]
pub(super) struct Target(SpotifyId, FileId);

pub(super) async fn locate(session: &Session, track: SpotifyId) -> Result<Target, Answer> {
    timeout(PATIENCE, find(session, track))
        .await
        .unwrap_or(Err(Answer::Unclear))
}

pub(super) async fn request(session: &Session, Target(track, file): Target) -> Answer {
    let reply = session.audio_key().request(track, file);
    match timeout(PATIENCE, reply).await {
        Ok(Ok(_)) => Answer::Given,
        Ok(Err(error)) => failure(&error),
        Err(_) => Answer::Unclear,
    }
}

pub(super) async fn check(session: &Session, track: SpotifyId) -> Answer {
    match locate(session, track).await {
        Ok(target) => request(session, target).await,
        Err(answer) => answer,
    }
}

// librespot reports only a refused key as unavailable. A timeout or a lost
// connection has another kind.
fn failure(error: &Error) -> Answer {
    match error.kind {
        ErrorKind::Unavailable => Answer::Refused,
        _ => Answer::Unclear,
    }
}

async fn find(session: &Session, id: SpotifyId) -> Result<Target, Answer> {
    let item = load(session, SpotifyUri::Track { id }).await?;
    if item.availability.is_err() {
        return Err(Answer::Missing);
    }
    if !item.files.is_empty() {
        return target(&item);
    }
    for uri in item.alternatives.into_iter().flat_map(|tracks| tracks.0) {
        if let Ok(item) = load(session, uri).await
            && item.availability.is_ok()
        {
            return target(&item);
        }
    }
    Err(Answer::Missing)
}

async fn load(session: &Session, uri: SpotifyUri) -> Result<AudioItem, Answer> {
    AudioItem::get_file(session, uri)
        .await
        .map_err(|_| Answer::Unclear)
}

fn target(item: &AudioItem) -> Result<Target, Answer> {
    let SpotifyUri::Track { id } = &item.track_id else {
        return Err(Answer::Missing);
    };
    choose(&item.files)
        .map(|file| Target(*id, file))
        .ok_or(Answer::Missing)
}

fn choose(files: &AudioFiles) -> Option<FileId> {
    FORMATS.iter().find_map(|format| files.get(format)).copied()
}
