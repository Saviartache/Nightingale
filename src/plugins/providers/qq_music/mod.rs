use super::{Site, Url, links};

pub(super) const SITE: Site = Site {
    artwork: &["y.gtimg.cn"],
    icon: '\u{f1d6}',
    ..Site::new("qq_music", "QQ Music", "y.qq.com", parse, [22, 185, 113])
};

fn parse(url: &Url) -> Option<String> {
    let path = links::path(url);
    let key = path
        .strip_prefix("n/ryqq/songDetail/")
        .or_else(|| path.strip_prefix("n/yqq/song/")?.strip_suffix(".html"))?;
    ((8..=32).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| format!("n/ryqq/songDetail/{key}"))
}
