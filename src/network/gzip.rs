use flate2::bufread::MultiGzDecoder;
use reqwest::header::{CONTENT_ENCODING, HeaderMap};
use std::io::Read;

#[cfg(test)]
#[path = "../../tests/network/gzip.rs"]
pub(crate) mod tests;

const TOO_LARGE: &str = "Превышен допустимый размер ответа";
const INVALID: &str = "Не удалось распаковать ответ сервера";

pub(crate) fn encoded(headers: &HeaderMap) -> Result<bool, &'static str> {
    let mut encodings = headers.get_all(CONTENT_ENCODING).iter();
    match (encodings.next(), encodings.next()) {
        (None, None) => Ok(false),
        (Some(v), None) if v.as_bytes().eq_ignore_ascii_case(b"identity") => Ok(false),
        (Some(v), None) if v.as_bytes().eq_ignore_ascii_case(b"gzip") => Ok(true),
        _ => Err("Неподдерживаемое сжатие ответа сервера"),
    }
}

pub(crate) fn decode(data: Vec<u8>, limit: usize) -> Result<Vec<u8>, &'static str> {
    if data.len() > limit {
        return Err(TOO_LARGE);
    }
    let mut bytes = Vec::with_capacity(data.len());
    MultiGzDecoder::new(data.as_slice())
        .take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > limit {
        return Err(TOO_LARGE);
    }
    Ok(bytes)
}
