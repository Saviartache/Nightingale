use reqwest::Url;

fn hex(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn digits(s: &str) -> bool {
    (1..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn signed(url: &Url) -> bool {
    if url.query().is_none_or(str::is_empty) {
        return false;
    }
    match url.domain() {
        Some("t4.bcbits.com") => {
            let Some((hash, id)) = url
                .path()
                .strip_prefix("/stream/")
                .and_then(|path| path.split_once("/mp3-128/"))
            else {
                return false;
            };
            hex(hash) && digits(id)
        }
        Some("prod-1.storage.jamendo.com") if url.path() == "/" => {
            let mut query = url.query_pairs();
            matches!(query.next(), Some((k, v)) if k == "trackid" && digits(&v))
                && matches!(query.next(), Some((k, v)) if k == "format" && v == "mp31")
                && matches!(query.next(), Some((k, v)) if k == "from" && !v.is_empty())
                && query.next().is_none()
        }
        _ => false,
    }
}
