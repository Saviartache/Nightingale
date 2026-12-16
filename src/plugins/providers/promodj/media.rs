use super::{AudioSource, INCOMPLETE, Provider, Url, html};
use crate::{core::PlaybackSource, network};
use reqwest::header::LOCATION;
use std::time::Duration;

const OFFLINE: &str = "Сервер PROMODJ временно недоступен";

pub(super) struct File {
    url: Url,
    pub format: &'static str,
    kbps: u32,
}

impl File {
    pub(super) fn quality(&self) -> String {
        format!("{} кбит/с", self.kbps)
    }

    fn parse(part: &str, id: &str) -> Option<Self> {
        let (tag, body) = part.split_once('>')?;
        let url = network::public_url(html::attr(tag, "href")?).ok()?;
        let mut path = url.path_segments()?;
        let route = path.next()?;
        if url.domain() != Some("promodj.com") || path.next()? != id {
            return None;
        }
        let filename = path.next()?;
        if path.next().is_some() || filename.to_ascii_lowercase().contains("%2f") {
            return None;
        }
        let (label, rate) = body.split_once('<')?.0.trim().split_once(',')?;
        let format = match (route, label, filename.rsplit_once('.')?.1) {
            ("source", "WAV", "wav") => "wav",
            ("source", "FLAC", "flac") => "flac",
            ("source", "AIFF", "aiff") => "aiff",
            ("download" | "source", "MP3", "mp3") => "mp3",
            _ => return None,
        };
        let kbps = rate.split_whitespace().next()?.parse().ok()?;
        (8..=32768)
            .contains(&kbps)
            .then_some(Self { url, format, kbps })
    }

    pub(super) async fn resolve(self, p: &Provider) -> Result<AudioSource, String> {
        let request = p
            .client
            .head(self.url.clone())
            .timeout(Duration::from_secs(8));
        let response = network::get(request).await.map_err(|_| OFFLINE)?;
        let url = if response.status().is_redirection() {
            let raw = response.headers().get(LOCATION).ok_or(INCOMPLETE)?;
            let cdn = network::public_url(raw.to_str().map_err(|_| INCOMPLETE)?)?;
            if !cdn.domain().is_some_and(|h| h.ends_with(".promodj.com"))
                || cdn.path().rsplit_once('.').map(|(_, ext)| ext) != Some(self.format)
            {
                return Err(INCOMPLETE.into());
            }
            cdn
        } else if response.status().is_success() {
            self.url.clone()
        } else {
            return Err(OFFLINE.into());
        };
        Ok(AudioSource {
            playback: PlaybackSource::Direct("promodj", url.to_string()),
            format: self.format.into(),
            quality: self.quality(),
            download: Some(url.into()),
        })
    }
}

pub(super) fn files(body: &str, id: &str) -> Vec<File> {
    let mut files: Vec<_> = body
        .split("<a ")
        .skip(1)
        .filter_map(|part| File::parse(part, id))
        .take(12)
        .collect();
    files.sort_by_key(|file| (file.format == "mp3", std::cmp::Reverse(file.kbps)));
    files.dedup_by_key(|file| (file.format, file.kbps));
    files.truncate(3);
    files
}
