// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use url::Url;

/// Keep the first paint independent of DNS, network access and working directory.
pub fn start_page() -> Url {
    let html = include_str!("start.html");
    let encoded: String = url::form_urlencoded::byte_serialize(html.as_bytes()).collect();
    let data = encoded.replace('+', "%20");
    Url::parse(&format!("data:text/html;charset=utf-8,{data}")).expect("static start page")
}

/// Parse an explicit web address. Search and local resources need separate policies.
/// Use only for user submissions, never as a substitute for engine security checks.
pub fn web_address(input: &str) -> Option<Url> {
    if input.chars().any(char::is_control) || input.contains('\\') {
        return None;
    }
    let url = Url::parse(input.trim()).ok()?;
    let allowed = matches!(url.scheme(), "https" | "http")
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none();
    allowed.then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_is_local_and_distinct_from_user_input() {
        let page = start_page();
        assert_eq!(page.scheme(), "data");
        assert!(page.fragment().is_none());
        assert!(page.as_str().contains("Aether"));
        assert!(web_address(page.as_str()).is_none());
    }

    #[test]
    fn preserves_paths_and_fragments() {
        let url = web_address(" https://EXAMPLE.org/a b#test ").unwrap();
        assert_eq!(url.as_str(), "https://example.org/a%20b#test");
        assert!(web_address("http://[::1]:8000/").is_some());
    }

    #[test]
    fn rejects_ambiguous_and_privileged_input() {
        for input in [
            "",
            "example.org",
            "javascript:alert(1)",
            "file:///etc/hosts",
            "https://user:pass@example.org",
            "https://exa\nmple.org",
            r"https:\example.org",
        ] {
            assert!(web_address(input).is_none(), "{input}");
        }
    }
}
