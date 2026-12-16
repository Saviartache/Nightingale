use super::Track;
use std::ops::Range;
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Page {
    query: String,
    tracks: Vec<Track>,
    at: Instant,
}

/// Keep a single result set when the site sends all hits in one request.
#[derive(Default)]
pub(super) struct Results(Mutex<Option<Page>>);

impl Results {
    pub(super) async fn window(
        &self,
        query: &str,
        range: Range<usize>,
        load: impl Future<Output = Result<Vec<Track>, String>>,
    ) -> Result<Vec<Track>, String> {
        let current = || self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(page) = current().as_ref()
            && page.query == query
            && page.at.elapsed() < Duration::from_secs(90)
        {
            return Ok(slice(&page.tracks, range));
        }
        let mut tracks = load.await?;
        tracks.truncate(200);
        let result = slice(&tracks, range);
        *current() = Some(Page {
            query: query.to_owned(),
            tracks,
            at: Instant::now(),
        });
        Ok(result)
    }
}

fn slice(tracks: &[Track], range: Range<usize>) -> Vec<Track> {
    tracks[range.start.min(tracks.len())..range.end.min(tracks.len())].to_vec()
}
