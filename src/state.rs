//! Address-bar resolution, search engines, internal routes and dark-page style.

use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};

/// One row of the search-engine table.
#[derive(Debug, Clone, Copy)]
pub struct SearchEngine {
    pub name: &'static str,
    /// `{}` is replaced with the percent-encoded query.
    pub template: &'static str,
}

/// The engines offered in Settings. DuckDuckGo is first, so it is the default.
pub const SEARCH_ENGINES: &[SearchEngine] = &[
    SearchEngine {
        name: "DuckDuckGo",
        template: "https://duckduckgo.com/?q={}",
    },
    SearchEngine {
        name: "Google",
        template: "https://www.google.com/search?gbv=1&q={}",
    },
    SearchEngine {
        name: "Brave",
        template: "https://search.brave.com/search?q={}",
    },
    SearchEngine {
        name: "Startpage",
        template: "https://www.startpage.com/do/search?q={}",
    },
    SearchEngine {
        name: "Bing",
        template: "https://www.bing.com/search?q={}",
    },
    SearchEngine {
        name: "Wikipedia",
        template: "https://en.wikipedia.org/w/index.php?search={}",
    },
];

pub const DEFAULT_ENGINE: usize = 0;

/// Sent to sites so they serve their normal, full-featured pages.
///
/// Browser-detection sites read the product token that sits where `Chrome/…`
/// normally does. Naming Quakon there is what makes them report Quakon instead
/// of the engine underneath. `Mozilla/5.0` and `AppleWebKit` stay because pages
/// sniff them to choose their layout.
pub const USER_AGENT: &str = concat!(
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Quakon/",
    env!("CARGO_PKG_VERSION")
);

/// Internal pages, served by the `quakon://` custom protocol.
pub const INTERNAL_HOME: &str = "quakon://home";
pub const INTERNAL_HISTORY: &str = "quakon://history";
pub const INTERNAL_DOWNLOADS: &str = "quakon://downloads";
pub const INTERNAL_SETTINGS: &str = "quakon://settings";
pub const INTERNAL_BOOKMARKS: &str = "quakon://bookmarks";
pub const INTERNAL_ABOUT: &str = "quakon://about";

pub const INTERNAL_ROUTES: &[&str] = &[
    INTERNAL_HOME,
    INTERNAL_HISTORY,
    INTERNAL_DOWNLOADS,
    INTERNAL_SETTINGS,
    INTERNAL_BOOKMARKS,
    INTERNAL_ABOUT,
];

/// A dark appearance for web pages that don't ship one.
///
/// Injected into pages as a user stylesheet. It is deliberately conservative:
/// only explicit light backgrounds are turned dark, and only text that sits on
/// them is lightened. Pages that already use a dark palette are left alone,
/// because the `@media (prefers-color-scheme: light)` guard plus WebKit's own
/// `prefers-color-scheme: dark` hint means well-built sites never see it.
pub const DARK_PAGE_CSS: &str = r#"
:root { color-scheme: dark !important; }

html, body {
  background-color: #0f1218 !important;
  color: #e8ecf3 !important;
}

body * {
  border-color: #2a3342 !important;
}

body p, body span, body div, body li, body td, body th, body strong, body em,
body label, body h1, body h2, body h3, body h4, body h5, body h6 {
  color: #e8ecf3;
}

body a, body a * { color: #8ab4f8; }
body a:visited, body a:visited * { color: #c58af9; }

/* Form controls follow the page. */
body input, body textarea, body select, body button {
  background-color: #1a202b !important;
  color: #e8ecf3 !important;
  border-color: #2a3342 !important;
}

/* Keep images and media as they are. */
body img, body video, body canvas, body svg { color-scheme: normal; }

/* Anything that sets its own light background still gets readable text. */
body [style*="background:#fff"], body [style*="background: #fff"],
body [style*="background-color:#fff"], body [style*="background-color: #fff"],
body [style*="background:white"], body [style*="background: white"] {
  color: #0f1218 !important;
}
"#;

/// Where a new tab starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NewTabPage {
    /// Quakon's home page with search tiles and shortcuts.
    #[default]
    Home,
    /// A blank page.
    Blank,
}

impl NewTabPage {
    pub const ALL: &'static [NewTabPage] = &[NewTabPage::Home, NewTabPage::Blank];

    pub fn key(self) -> &'static str {
        match self {
            NewTabPage::Home => "home",
            NewTabPage::Blank => "blank",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            NewTabPage::Home => "Home page",
            NewTabPage::Blank => "Blank page",
        }
    }

    pub fn from_key(key: &str) -> Option<NewTabPage> {
        Self::ALL.iter().copied().find(|page| page.key() == key)
    }
}

/// True when `input` is one of our internal routes.
pub fn is_internal(input: &str) -> bool {
    let trimmed = input.trim();
    INTERNAL_ROUTES
        .iter()
        .any(|route| trimmed.eq_ignore_ascii_case(route))
}

/// Classify user input the way a browser address bar should.
///
/// Rules, in order:
/// 1. Internal `quakon://` routes pass through untouched.
/// 2. Input with an explicit scheme (`https:`, `file:`, `about:`, …) passes through.
/// 3. Anything that looks like a host (`example.com`, `localhost:8080`,
///    `192.168.1.1`) gets `https://` prepended.
/// 4. Everything else becomes a search on the active engine.
pub fn resolve_input(input: &str, engine: usize) -> String {
    let trimmed = input.trim();

    if trimmed.is_empty() {
        return INTERNAL_HOME.to_string();
    }

    if is_internal(trimmed) {
        return trimmed.to_string();
    }

    if has_scheme(trimmed) {
        return trimmed.to_string();
    }

    if looks_like_host(trimmed) {
        return format!("https://{trimmed}");
    }

    search_url(trimmed, engine)
}

/// Build a search URL for `query` using the engine at `engine` (clamped).
pub fn search_url(query: &str, engine: usize) -> String {
    let engine = SEARCH_ENGINES
        .get(engine)
        .unwrap_or(&SEARCH_ENGINES[DEFAULT_ENGINE]);
    let encoded = percent_encode(query);
    engine.template.replace("{}", &encoded)
}

/// Percent-encode a query string for use in a URL.
pub fn percent_encode(input: &str) -> String {
    utf8_percent_encode(input, NON_ALPHANUMERIC).to_string()
}

/// Host portion of a URL, for display in the address bar.
pub fn display_host(url: &str) -> String {
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let host = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(without_scheme);
    host.trim_start_matches("www.").to_string()
}

/// The site a URL belongs to, for per-site settings.
///
/// Unlike [`display_host`] this keeps `www.` and lowercases the result, so
/// `https://WWW.Example.com/a` and `https://www.example.com/b` are one site.
/// Returns `None` for internal pages, blank tabs and anything without a real
/// host — those have no site to configure.
pub fn site_host(url: &str) -> Option<String> {
    if is_internal(url) || !url.contains("://") {
        return None;
    }
    let without_scheme = url.split_once("://").map(|(_, rest)| rest)?;
    let host = without_scheme
        .split(['/', '?', '#'])
        .next()?
        .split(':')
        .next()?;
    if host.is_empty() {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

/// Does this start with an explicit URL scheme?
///
/// Only `scheme://…` counts, plus a short list of opaque schemes that carry no
/// `//`. This deliberately does *not* treat `localhost:8080` or
/// `example.com:443` as schemes — the colon there is a port separator.
fn has_scheme(input: &str) -> bool {
    if let Some((scheme, _rest)) = input.split_once("://") {
        let mut chars = scheme.chars();
        let starts_alpha = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
        return starts_alpha
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.');
    }

    const OPAQUE_SCHEMES: &[&str] = &[
        "mailto:",
        "about:",
        "data:",
        "javascript:",
        "file:",
        "view-source:",
        "blob:",
    ];
    let lower = input.to_ascii_lowercase();
    OPAQUE_SCHEMES
        .iter()
        .any(|scheme| lower.starts_with(scheme))
}

/// Heuristic: does this look like a hostname rather than a search phrase?
fn looks_like_host(input: &str) -> bool {
    if input.contains(char::is_whitespace) {
        return false;
    }

    let host = input.split(['/', '?', '#']).next().unwrap_or(input);
    let host_no_port = host.split(':').next().unwrap_or(host);

    if host_no_port.eq_ignore_ascii_case("localhost") {
        return true;
    }

    if host_no_port
        .split('.')
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        && host_no_port.split('.').count() == 4
    {
        return true;
    }

    match host_no_port.rsplit_once('.') {
        Some((_, tld)) => tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_goes_home() {
        assert_eq!(resolve_input("", 0), INTERNAL_HOME);
        assert_eq!(resolve_input("   ", 0), INTERNAL_HOME);
    }

    #[test]
    fn internal_routes_pass_through() {
        assert_eq!(resolve_input("quakon://settings", 0), INTERNAL_SETTINGS);
        assert_eq!(resolve_input("quakon://about", 0), INTERNAL_ABOUT);
    }

    #[test]
    fn schemes_pass_through() {
        assert_eq!(
            resolve_input("https://example.com/a", 0),
            "https://example.com/a"
        );
        assert_eq!(resolve_input("file:///tmp/x.html", 0), "file:///tmp/x.html");
    }

    #[test]
    fn bare_hosts_get_https() {
        assert_eq!(resolve_input("example.com", 0), "https://example.com");
        assert_eq!(resolve_input("localhost:8080", 0), "https://localhost:8080");
        assert_eq!(resolve_input("192.168.1.1", 0), "https://192.168.1.1");
    }

    #[test]
    fn phrases_become_searches() {
        let url = resolve_input("rust programming", 0);
        assert!(url.starts_with("https://duckduckgo.com/?q=rust"));
    }

    #[test]
    fn search_engine_selection() {
        assert!(search_url("x", 1).contains("google.com"));
        assert!(search_url("x", 99).contains("duckduckgo.com"));
        assert!(search_url("x", 4).contains("bing.com"));
        assert!(search_url("x", 5).contains("wikipedia.org"));
    }

    #[test]
    fn host_display_strips_www() {
        assert_eq!(display_host("https://www.example.com/a?b=1"), "example.com");
    }

    #[test]
    fn site_host_groups_www_and_ports() {
        assert_eq!(
            site_host("https://WWW.Example.com/a").as_deref(),
            Some("www.example.com")
        );
        assert_eq!(
            site_host("https://example.com:8443/a").as_deref(),
            Some("example.com")
        );
        assert_eq!(site_host("quakon://settings"), None);
        assert_eq!(site_host("about:blank"), None);
    }

    #[test]
    fn new_tab_page_round_trips() {
        for page in NewTabPage::ALL {
            assert_eq!(NewTabPage::from_key(page.key()), Some(*page));
        }
        assert_eq!(NewTabPage::from_key("nonsense"), None);
    }
}
