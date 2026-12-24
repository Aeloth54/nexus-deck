//! Who can come in: a key for phones, an origin check for all.

use axum::http::{HeaderMap, header};
use std::net::{IpAddr, SocketAddr};
use std::path::{Component, Path, PathBuf};

/// 32 random hexadecimal characters.
pub fn new_key() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// From this same PC.
pub fn local(peer: SocketAddr) -> bool {
    peer.ip().to_canonical().is_loopback()
}

/// `Host` must be an IP address or `localhost` (any other name could be a site pointing to this PC)
/// and `Origin`, if present, must match.
pub fn same_site(headers: &HeaderMap) -> bool {
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else {
        return false;
    };
    let name = host
        .parse::<SocketAddr>()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| host.split_once(':').map_or(host, |(n, _)| n).to_owned());
    if name != "localhost" && name.parse::<IpAddr>().is_err() {
        return false;
    }
    match headers.get(header::ORIGIN) {
        None => true,
        Some(origin) => origin
            .to_str()
            .is_ok_and(|o| o.strip_prefix("http://") == Some(host)),
    }
}

/// Only pictures, only inside the icons folder.
pub fn safe_icon_path(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let image = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["png", "jpg", "jpeg", "webp", "gif", "ico"].contains(&e.to_lowercase().as_str())
    });
    let inside = path.components().all(|c| match c {
        Component::Normal(part) => !part.to_string_lossy().contains(':'),
        _ => false,
    });
    (image && inside).then(|| path.to_path_buf())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn headers(host: &str, origin: Option<&str>) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(header::HOST, host.parse().unwrap());
        if let Some(o) = origin {
            h.insert(header::ORIGIN, o.parse().unwrap());
        }
        h
    }

    #[test]
    fn the_pc_recognizes_itself() {
        assert!(local("127.0.0.1:5000".parse().unwrap()));
        assert!(local("[::ffff:127.0.0.1]:5000".parse().unwrap()));
        assert!(!local("192.168.1.20:5000".parse().unwrap()));
    }

    #[test]
    fn other_sites_stay_out() {
        assert!(same_site(&headers(
            "192.168.1.5:8100",
            Some("http://192.168.1.5:8100")
        )));
        assert!(same_site(&headers("localhost:8100", None)));
        assert!(!same_site(&headers(
            "127.0.0.1:8100",
            Some("https://sito.example")
        )));
        assert!(
            !same_site(&headers("sito.example:8100", None)),
            "DNS pointing to the PC"
        );
        assert!(!same_site(&HeaderMap::new()));
    }

    #[test]
    fn there_is_no_way_out_of_the_icons() {
        assert!(safe_icon_path("apps/store.png").is_some());
        for bad in [
            "../secrets.json",
            "../x.png",
            "/etc/x.png",
            "C:/x.png",
            "a/../../x.png",
            "x.png:ads.png",
            "x.json",
        ] {
            assert!(safe_icon_path(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn keys_are_long_and_different() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
}
