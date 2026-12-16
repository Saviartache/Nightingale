use super::{Chunk, READ_TIMEOUT, Remote, SegmentError, Segments};
use crate::core::engine::retry::Forbidden;
use std::time::Duration;

pub(super) async fn attempt(
    source: &Segments,
    position: u64,
    timeout: Duration,
) -> Result<Chunk, SegmentError> {
    tokio::time::timeout(timeout, source.read(position))
        .await
        .map_err(|_| SegmentError::Interrupted("Истекло время ожидания аудиоданных".into()))?
}

pub(super) async fn read(
    remote: &Remote,
    source: &mut Segments,
    position: u64,
) -> Result<Chunk, SegmentError> {
    let mut retry = Forbidden::default();
    let mut refusals = 0;
    loop {
        let delay = match attempt(source, position, READ_TIMEOUT).await {
            Err(SegmentError::Forbidden(delay)) if source.0.provider() == "youtube" => delay,
            other => return other,
        };
        refusals += 1;
        if refusals == 2 {
            let (_, result) = tokio::join!(retry.wait(delay), renew(remote, source));
            result?;
            refusals = 0;
        } else {
            retry.wait(delay).await;
        }
    }
}

pub(super) async fn renew(remote: &Remote, source: &mut Segments) -> Result<(), SegmentError> {
    if source.0.version().is_none_or(str::is_empty) {
        return Ok(());
    }
    let Some(refresh) = source.0.refresh() else {
        return Ok(());
    };
    // Keep retrying the original address if refreshing the public link failed.
    let Ok(Ok(next)) = tokio::time::timeout(READ_TIMEOUT, refresh).await else {
        return Ok(());
    };
    if next.matches_recording(source.0.as_ref()) {
        remote.validate(next.0.provider(), next.0.url())?;
        *source = next;
    }
    Ok(())
}
