use super::api::Api;
use super::oauth::Marks;
use super::{PlaybackAccess, catalog, key, links};

#[cfg(test)]
#[path = "../../../../tests/plugins/providers/spotify/check.rs"]
mod tests;

pub(super) async fn playback(api: Api, again: bool) -> Result<PlaybackAccess, String> {
    let user = api.user()?;
    if again {
        user.access.reset();
    } else if user.catalog.lock().await.marks.given {
        return Ok(PlaybackAccess::Unknown);
    }
    let tracks = catalog::recommendations(&api).await?;
    let ids: Vec<_> = tracks
        .iter()
        .filter_map(|track| links::track_id(&track.id))
        .collect();
    let request = |id| key::check(&user.session, id);
    user.access.probe(ids, request).await;
    api.ensure_current(&user)?;
    let mut token = user.catalog.lock().await;
    let (access, marks) = verdict(
        user.access.given(),
        user.access.closed(),
        again,
        token.marks,
    );
    token.mark(marks).await?;
    Ok(access)
}

fn verdict(given: bool, closed: bool, again: bool, marks: Marks) -> (PlaybackAccess, Marks) {
    match (given, closed) {
        (true, _) => (
            PlaybackAccess::Open,
            Marks {
                given: true,
                told: false,
            },
        ),
        (_, true) if again || !marks.told => (
            PlaybackAccess::Closed,
            Marks {
                given: false,
                told: true,
            },
        ),
        _ => (PlaybackAccess::Unknown, marks),
    }
}
