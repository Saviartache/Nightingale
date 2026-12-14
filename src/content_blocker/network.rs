use std::net::IpAddr;

use reqwest::Url;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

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
    let host = url.domain().ok_or(invalid)?.trim_end_matches('.');
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || (url.query().is_some()
            && !(host.ends_with(".googlevideo.com") && url.path() == "/videoplayback"))
        || url.fragment().is_some()
        || !host.contains('.')
        || host.ends_with(".localhost")
        || host.ends_with(".local")
    {
        return Err(invalid.into());
    }
    Ok(url)
}

/// Filter the addresses actually used by the connector, without a separate DNS preflight.
pub struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let addresses = tokio::net::lookup_host((name.as_str().to_owned(), 0)).await?;
            let public: Addrs = Box::new(addresses.filter(move |addr| {
                routable(addr.ip()) || tunnel_address(name.as_str(), addr.ip())
            }));
            Ok(public)
        })
    }
}

// Some system tunnels resolve public services into the RFC 2544 benchmark range.
// Allow only fixed HTTPS origins with certificate checks and no redirection.
fn tunnel_address(host: &str, ip: IpAddr) -> bool {
    let IpAddr::V4(addr) = ip.to_canonical() else {
        return false;
    };
    matches!(addr.octets(), [198, 18..=19, _, _])
        && (matches!(
            host,
            "www.youtube.com" | "i.ytimg.com" | "easylist.to" | "upload.wikimedia.org"
        ) || host.ends_with(".googlevideo.com"))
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
mod tests {
    use super::*;

    #[test]
    fn rejects_private_and_mapped_addresses() {
        for address in [
            "0.0.0.0",
            "127.0.0.1",
            "::ffff:127.0.0.1",
            "169.254.169.254",
            "100.64.1.1",
            "192.168.3.2",
            "fe80::1",
            "::1",
            "fc00::1",
        ] {
            assert!(!routable(address.parse().unwrap()), "{address}");
        }
        assert!(routable("1.1.1.1".parse().unwrap()));
        assert!(routable("2606:4700:4700::1111".parse().unwrap()));
    }

    #[test]
    fn tunnel_addresses_are_restricted_to_media_services() {
        let address = "198.18.0.19".parse().unwrap();
        assert!(!routable(address));
        assert!(tunnel_address("www.youtube.com", address));
        assert!(tunnel_address("upload.wikimedia.org", address));
        assert!(!tunnel_address("upload.wikimedia.org.invalid", address));
        assert!(!tunnel_address("example.org", address));
        assert!(!tunnel_address("badgooglevideo.com", address));
        assert!(!tunnel_address(
            "www.youtube.com",
            "127.0.0.1".parse().unwrap()
        ));
    }
}
