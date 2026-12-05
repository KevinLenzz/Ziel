//! Address-bar policy shared by the desktop client, renderer and Web fallback.

use url::Url;

pub(super) const MAX_ADDRESS_BYTES: usize = 8 * 1024;

pub(super) fn parse_http(address: &str) -> Option<Url> {
    let address = address.trim();
    if address.len() > MAX_ADDRESS_BYTES || address.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(address).ok()?;
    if url.as_str().len() > MAX_ADDRESS_BYTES
        || !matches!(url.scheme(), "http" | "https")
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    Some(url)
}
