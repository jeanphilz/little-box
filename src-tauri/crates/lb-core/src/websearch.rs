//! Web search offered by the launcher: the engines, and the address built from
//! what the user typed.

/// Engine ids with their address template; `{query}` is replaced by the
/// encoded search. The first one is the default.
pub const ENGINES: [(&str, &str); 7] = [
    ("google", "https://www.google.com/search?q={query}"),
    ("duckduckgo", "https://duckduckgo.com/?q={query}"),
    ("bing", "https://www.bing.com/search?q={query}"),
    ("brave", "https://search.brave.com/search?q={query}"),
    ("ecosia", "https://www.ecosia.org/search?q={query}"),
    ("startpage", "https://www.startpage.com/do/search?q={query}"),
    ("qwant", "https://www.qwant.com/?q={query}"),
];

/// Choice that uses the address typed by the user.
pub const CUSTOM: &str = "custom";

pub const DEFAULT: &str = ENGINES[0].0;

const PLACEHOLDER: &str = "{query}";

/// Is `engine` one of the known ids, or the custom choice?
pub fn is_engine(engine: &str) -> bool {
    engine == CUSTOM || ENGINES.iter().any(|(id, _)| *id == engine)
}

/// A usable custom template: an `http(s)` address with `{query}` somewhere
/// after the host, so that what is typed can never change the host.
pub fn valid_template(template: &str) -> bool {
    let Some(rest) = template
        .strip_prefix("https://")
        .or_else(|| template.strip_prefix("http://"))
    else {
        return false;
    };
    if template
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let Some(host_end) = rest.find(['/', '?', '#']) else {
        return false;
    };
    let host = &rest[..host_end];
    !host.is_empty() && !host.contains(PLACEHOLDER) && rest[host_end..].contains(PLACEHOLDER)
}

/// Template of the chosen engine. An invalid custom one falls back to the
/// default engine.
pub fn template<'a>(engine: &str, custom: &'a str) -> &'a str {
    if engine == CUSTOM && valid_template(custom) {
        return custom;
    }
    ENGINES
        .iter()
        .find(|(id, _)| *id == engine)
        .map_or(ENGINES[0].1, |(_, template)| template)
}

/// Strict encoding: the input cannot change the structure of the address.
pub fn encode(query: &str) -> String {
    query
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                (byte as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

/// Address to open for a search.
pub fn url(engine: &str, custom: &str, query: &str) -> String {
    template(engine, custom).replace(PLACEHOLDER, &encode(query))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_address_of_each_engine() {
        for (id, _) in ENGINES {
            let address = url(id, "", "a b");
            assert!(address.starts_with("https://"), "{id}");
            assert!(address.ends_with("a%20b"), "{id}");
        }
    }

    #[test]
    fn an_unknown_engine_uses_the_default() {
        assert_eq!(url("nope", "", "x"), url(DEFAULT, "", "x"));
    }

    #[test]
    fn encodes_everything_but_plain_characters() {
        assert_eq!(encode("é&#=/"), "%C3%A9%26%23%3D%2F");
        assert_eq!(encode("a-b_c.d9"), "a-b_c.d9");
    }

    #[test]
    fn accepts_a_custom_template() {
        let custom = "https://example.com/search?q={query}&hl=en";
        assert!(valid_template(custom));
        assert_eq!(
            url(CUSTOM, custom, "x y"),
            "https://example.com/search?q=x%20y&hl=en"
        );
    }

    #[test]
    fn refuses_unsafe_templates() {
        for bad in [
            "",
            "example.com/?q={query}",
            "ftp://example.com/?q={query}",
            "javascript:alert({query})",
            "https://example.com/",
            "https://{query}.example.com/",
            "https://example.com{query}",
            "https:///?q={query}",
            "https://exa mple.com/?q={query}",
        ] {
            assert!(!valid_template(bad), "{bad}");
        }
    }

    #[test]
    fn an_invalid_custom_template_falls_back_to_the_default() {
        assert_eq!(url(CUSTOM, "nonsense", "x"), url(DEFAULT, "", "x"));
    }
}
