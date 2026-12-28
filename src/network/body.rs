use reqwest::Response;

#[derive(Debug)]
pub enum BodyError {
    TooLarge,
    Transport(reqwest::Error),
}

/// Collects a complete response without holding more than `limit` bytes.
pub async fn read_body(mut response: Response, limit: usize) -> Result<Vec<u8>, BodyError> {
    let expected = response.content_length().unwrap_or_default();
    if expected > limit as u64 {
        return Err(BodyError::TooLarge);
    }
    let mut data = Vec::with_capacity(expected as usize);
    while let Some(chunk) = response.chunk().await.map_err(BodyError::Transport)? {
        if chunk.len() > limit - data.len() {
            return Err(BodyError::TooLarge);
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}
