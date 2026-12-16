use reqwest::Url;

fn hex(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn digits(s: &str) -> bool {
    (1..=20).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn radio(url: &Url) -> bool {
    if !matches!(
        (url.domain(), url.port()),
        (Some("pub0101.101.ru"), None) | (Some("pub0102.101.ru" | "srv11.gpmradio.ru"), Some(8443))
    ) {
        return false;
    }
    let Some(path) = url.path().strip_prefix("/stream/pro/") else {
        return false;
    };
    let Some((codec, rest)) = path.split_once('/') else {
        return false;
    };
    let Some((rate, channel)) = rest.split_once('/') else {
        return false;
    };
    let Some(ticket) = url.query().and_then(|s| s.strip_prefix("token=")) else {
        return false;
    };
    matches!(codec, "aac" | "mp3")
        && digits(rate)
        && rate
            .parse::<u16>()
            .is_ok_and(|kbps| (16..=512).contains(&kbps))
        && digits(channel)
        && !channel.starts_with('0')
        && (16..=2048).contains(&ticket.len())
        && ticket
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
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
