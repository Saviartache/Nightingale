use std::net::IpAddr;

use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

use crate::config::network::{SIGNED_MEDIA, TUNNEL_HOSTS, TUNNEL_SUFFIXES};

/// Only public, durable URLs. Signed URLs must be resolved again by their provider.
pub fn public_url(raw: &str) -> Result<Url, String> {
    let url = stream_url(raw)?;
    if url.query().is_some() || raw.len() > 4096 {
        return Err("Нужна постоянная HTTPS-ссылка без параметров".into());
    }
    Ok(url)
}

pub(crate) fn stream_url(raw: &str) -> Result<Url, String> {
    let invalid = "Нужна публичная HTTPS-ссылка без параметров и учётных данных";
    if raw.len() > 8192 || raw.chars().any(char::is_control) {
        return Err(invalid.into());
    }
    let url = Url::parse(raw.trim()).map_err(|_| invalid)?;
    let domain = url.domain().ok_or(invalid)?;
    let host = domain.trim_end_matches('.');
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || (url.query().is_some() && !signed_media(domain, url.path()))
        || url.fragment().is_some()
        || !host.contains('.')
        || host.ends_with(".localhost")
        || host.ends_with(".local")
    {
        return Err(invalid.into());
    }
    Ok(url)
}

fn signed_media(host: &str, path: &str) -> bool {
    #[cfg(feature = "soundcloud")]
    if crate::config::network::soundcloud_media(host, path)
        || (path.ends_with(".m3u8") && crate::config::network::soundcloud_hls(host, path))
    {
        return true;
    }
    SIGNED_MEDIA
        .iter()
        .any(|&(suffix, allowed)| host.ends_with(suffix) && path == allowed)
}

/// Filter the addresses actually used by the connector, without a separate DNS preflight.
pub struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        resolve(name, |host, ip| routable(ip) || tunnel_address(host, ip))
    }
}

#[cfg(feature = "desktop")]
pub(super) struct UpdateResolver;

#[cfg(feature = "desktop")]
impl Resolve for UpdateResolver {
    fn resolve(&self, name: Name) -> Resolving {
        resolve(name, update_address)
    }
}

#[cfg(feature = "desktop")]
fn update_address(host: &str, ip: IpAddr) -> bool {
    matches!(
        host,
        "api.github.com" | "github.com" | "release-assets.githubusercontent.com"
    ) && (routable(ip) || tunnel_range(ip))
}

fn resolve(name: Name, allowed: fn(&str, IpAddr) -> bool) -> Resolving {
    Box::pin(async move {
        let addresses = tokio::net::lookup_host((name.as_str().to_owned(), 0)).await?;
        let public: Addrs =
            Box::new(addresses.filter(move |addr| allowed(name.as_str(), addr.ip())));
        Ok(public)
    })
}

// Some system tunnels resolve public services into the RFC 2544 benchmark range.
// Allow only fixed HTTPS origins with certificate checks and no redirection.
fn tunnel_range(ip: IpAddr) -> bool {
    matches!(ip.to_canonical(), IpAddr::V4(addr) if matches!(addr.octets(), [198, 18..=19, _, _]))
}

fn tunnel_address(host: &str, ip: IpAddr) -> bool {
    if !tunnel_range(ip) {
        return false;
    }
    #[cfg(feature = "zaycev")]
    if crate::config::network::zaycev_cdn(host) {
        return true;
    }
    TUNNEL_HOSTS.contains(&host) || TUNNEL_SUFFIXES.iter().any(|&suffix| host.ends_with(suffix))
}

fn routable(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(addr) => {
            let [a, b, c, _] = addr.octets();
            a != 0
                && a < 224
                && !addr.is_loopback()
                && !addr.is_link_local()
                && !addr.is_private()
                && !addr.is_documentation()
                && !matches!(
                    (a, b, c),
                    (100, 64..=127, _) | (198, 18..=19, _) | (192, 0, 0)
                )
        }
        IpAddr::V6(addr) => {
            let [first, second, ..] = addr.segments();
            matches!(first, 0x2000..=0x3fff)
                && !matches!((first, second), (0x2001, 0..=0x1ff | 0xdb8) | (0x2002, _))
        }
    }
}

#[cfg(test)]
#[path = "../../tests/network/policy.rs"]
mod tests;
