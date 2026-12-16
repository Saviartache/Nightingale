use super::{INVALID, Site, Track, Url, bandcamp};

pub(super) fn number(s: &str) -> bool {
    (1..=20).contains(&s.len())
        && !s.starts_with('0')
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u64>().is_ok()
}

pub(super) fn slug(s: &str) -> bool {
    (1..=256).contains(&s.len())
        && !matches!(s, "." | "..")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

pub(super) fn path(url: &Url) -> &str {
    let path = &url.path()[1..];
    path.strip_suffix('/').unwrap_or(path)
}

pub(super) fn numeric(url: &Url, prefix: &str) -> Option<String> {
    let path = path(url);
    number(path.strip_prefix(prefix)?).then(|| path.to_owned())
}

pub(super) fn param(url: &Url, key: &str) -> Option<String> {
    let mut values = url.query_pairs().filter(|(k, _)| k == key);
    let (_, value) = values.next()?;
    values.next().is_none().then(|| value.into_owned())
}

pub(super) fn safe(url: &Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.as_str().len() <= 4096
}

impl Site {
    pub(super) fn owns(&self, url: &Url) -> bool {
        safe(url)
            && url.domain().is_some_and(|host| {
                host == self.host
                    || self.aliases.contains(&host)
                    || (self.id == "bandcamp" && bandcamp::artist(host).is_some())
            })
    }

    pub(super) fn key(&self, url: &Url) -> Option<String> {
        self.owns(url).then_some(())?;
        (self.parse)(url)
    }

    pub(super) fn address(&self, key: &str) -> Result<Url, String> {
        if key.is_empty() || key.len() > 1024 || key.chars().any(char::is_control) {
            return Err(INVALID.into());
        }
        let raw = if self.id == "bandcamp" {
            let (artist, path) = key.split_once('/').ok_or(INVALID)?;
            format!("https://{artist}.bandcamp.com/{path}")
        } else if self.id == "promodj" {
            format!("https://{}/{}", self.host, key.replace(':', "/"))
        } else {
            format!("https://{}/{key}", self.host)
        };
        let url = Url::parse(&raw).map_err(|_| INVALID)?;
        if !self.owns(&url) {
            return Err(INVALID.into());
        }
        Ok(url)
    }

    pub(super) fn url(&self, key: &str) -> Result<Url, String> {
        let url = self.address(key)?;
        if (self.parse)(&url).as_deref() != Some(key) {
            return Err(INVALID.into());
        }
        Ok(url)
    }

    pub(super) fn track(&self, key: String) -> Track {
        let tail = key
            .trim_end_matches('/')
            .rsplit(['/', '=', ':'])
            .next()
            .unwrap_or_default();
        Track {
            id: format!("{}:{key}", self.id),
            provider: self.id.into(),
            title: format!("{} · {tail}", self.name),
            source_id: key,
            ..Track::default()
        }
    }
}
