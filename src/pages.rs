//! Internal `quakon://` pages: home, history, bookmarks, downloads,
//! settings and about. Styled with Quakon's own design system.

use crate::state::{self, NewTabPage};
use crate::storage::{format_bytes, timestamp_label, Store};
use crate::update::{self, Status};

/// Version string shown in the footer and on the About page.
pub const VERSION: &str = update::CURRENT;

/// The Quakon wordmark, drawn inline so the pages need no external assets.
const LOGO: &str = r##"<svg class="mark" viewBox="0 0 256 256" width="30" height="30" aria-hidden="true">
<rect width="256" height="256" rx="56" fill="#141922"/>
<circle cx="116" cy="114" r="68" fill="none" stroke="#f2c14e" stroke-width="16"/>
<path d="M157 155 L207 205" stroke="#f2c14e" stroke-width="16" stroke-linecap="round"/>
<path d="M74 140 C58 140 46 128 46 113 C46 96 59 82 76 82 C86 82 95 86 101 93 L101 87 C101 70 114 57 131 57 C148 57 161 70 161 87 C161 88 161 90 161 91 C168 96 172 104 172 113 C172 128 160 140 144 140 Z" fill="#f7c948"/>
<path d="M160 104 C174 100 188 104 193 112 C188 120 174 124 160 119 Z" fill="#e8892b"/>
<circle cx="135" cy="88" r="7" fill="#12151a"/>
<circle cx="137.5" cy="85.5" r="2.4" fill="#fff" opacity=".9"/>
</svg>"##;

/// The design system: one dark palette, everywhere.
pub const STYLE: &str = r#"
:root {
  --bg: #0f1218;
  --bg-2: #151a23;
  --panel: #1a202b;
  --panel-2: #202834;
  --edge: #2a3342;
  --edge-soft: #232b38;
  --text: #e8ecf3;
  --muted: #8e99ac;
  --faint: #6b7688;
  --accent: #f2c14e;
  --accent-ink: #1a1405;
  --danger: #e5484d;
  --ok: #4ec98a;
  --radius: 12px;
  --shadow: 0 1px 2px rgba(0,0,0,.4), 0 8px 24px rgba(0,0,0,.18);
}
* { box-sizing: border-box; }
html, body { height: 100%; }
body {
  margin: 0;
  background: var(--bg);
  color: var(--text);
  font: 15px/1.6 -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto,
        "Helvetica Neue", Arial, sans-serif;
  -webkit-font-smoothing: antialiased;
}
a { color: inherit; }
::selection { background: var(--accent); color: var(--accent-ink); }

/* --- top bar --- */
.topbar {
  display: flex; align-items: center; gap: 12px;
  padding: 14px 28px;
  border-bottom: 1px solid var(--edge-soft);
  background: color-mix(in srgb, var(--bg) 88%, transparent);
  position: sticky; top: 0; backdrop-filter: blur(8px); z-index: 5;
}
.brand {
  display: flex; align-items: center; gap: 10px;
  font-weight: 700; font-size: 16px; letter-spacing: -0.02em;
  text-decoration: none; color: var(--text);
}
.brand .mark { border-radius: 8px; }
.nav { display: flex; gap: 4px; margin-left: 8px; flex-wrap: wrap; }
.nav a {
  padding: 6px 12px; border-radius: 8px; text-decoration: none;
  color: var(--muted); font-size: 13.5px; font-weight: 500;
}
.nav a:hover { background: var(--panel-2); color: var(--text); }
.nav a.active { background: var(--panel-2); color: var(--text); }

/* --- layout --- */
main { max-width: 900px; margin: 0 auto; padding: 40px 28px 72px; }
.page-head { margin-bottom: 26px; }
.page-head h1 { font-size: 27px; margin: 0 0 6px; letter-spacing: -0.025em; }
.page-head p { margin: 0; color: var(--muted); }
h2 {
  font-size: 12px; text-transform: uppercase; letter-spacing: 0.09em;
  color: var(--faint); margin: 34px 0 12px; font-weight: 700;
}

/* --- home --- */
.hero { text-align: center; padding: 34px 0 26px; }
.hero h1 { font-size: 44px; margin: 14px 0 8px; letter-spacing: -0.035em; }
.hero h1 .dot { color: var(--accent); }
.hero p { color: var(--muted); margin: 0; font-size: 16px; }
.hero .mark { width: 66px; height: 66px; border-radius: 16px; box-shadow: var(--shadow); }
.searchbox {
  display: flex; gap: 8px; max-width: 620px; margin: 24px auto 0;
}
.searchbox input[type="search"] {
  flex: 1; min-width: 0;
  background: var(--panel); color: var(--text);
  border: 1px solid var(--edge); border-radius: 999px;
  padding: 13px 20px; font-size: 15px; font-family: inherit;
  outline: none; transition: border-color .12s, box-shadow .12s;
}
.searchbox input[type="search"]::placeholder { color: var(--faint); }
.searchbox input[type="search"]:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 22%, transparent);
}
.searchbox button {
  background: var(--accent); color: var(--accent-ink);
  border: 0; border-radius: 999px; padding: 0 22px;
  font: inherit; font-weight: 600; cursor: pointer;
}
.searchbox button:hover { filter: brightness(1.06); }
.searchhint {
  text-align: center; color: var(--faint); font-size: 12.5px; margin-top: 10px;
}

.tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); gap: 12px; }
.tile {
  display: flex; align-items: center; gap: 12px;
  background: var(--panel); border: 1px solid var(--edge);
  border-radius: var(--radius); padding: 14px 16px;
  text-decoration: none; color: var(--text);
  transition: border-color .12s, transform .12s;
}
.tile:hover { border-color: var(--accent); transform: translateY(-1px); }
.tile .glyph {
  width: 34px; height: 34px; border-radius: 9px; flex: none;
  display: grid; place-items: center;
  background: var(--panel-2); color: var(--accent);
  font-weight: 700; font-size: 13px; text-transform: uppercase;
}
.tile .body { min-width: 0; }
.tile .name { display: block; font-weight: 600; font-size: 14px; }
.tile .sub {
  display: block; color: var(--muted); font-size: 12.5px;
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
}

/* --- lists --- */
ul.rows { list-style: none; margin: 0; padding: 0; }
ul.rows li {
  background: var(--panel); border: 1px solid var(--edge);
  border-radius: var(--radius); margin-bottom: 8px; overflow: hidden;
}
ul.rows li a {
  display: flex; gap: 14px; align-items: baseline;
  padding: 13px 16px; text-decoration: none; color: var(--text);
}
ul.rows li a:hover { background: var(--panel-2); }
.row-title { font-weight: 500; }
.row-meta {
  display: block; color: var(--muted); font-size: 12.5px; margin-top: 2px;
  overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
}
.row-time { margin-left: auto; color: var(--faint); font-size: 12px; flex: none; }
.row-favicon {
  width: 20px; height: 20px; border-radius: 5px; flex: none;
  display: grid; place-items: center; background: var(--panel-2);
  color: var(--accent); font-size: 10.5px; font-weight: 700;
  align-self: center; text-transform: uppercase;
}

/* --- empty state --- */
.empty {
  text-align: center; padding: 56px 24px; color: var(--muted);
  border: 1px dashed var(--edge); border-radius: var(--radius);
}
.empty .big { font-size: 30px; display: block; margin-bottom: 10px; }
.empty a { color: var(--accent); text-decoration: none; font-weight: 600; }

/* --- forms --- */
form.settings { max-width: 620px; }
.field { margin: 0 0 22px; }
.field > label {
  display: block; font-weight: 600; font-size: 13.5px; margin-bottom: 4px;
}
.field .hint { display: block; color: var(--muted); font-size: 12.5px; margin-bottom: 8px; }
select, input[type=text] {
  width: 100%; padding: 10px 12px; background: var(--bg-2);
  color: var(--text); border: 1px solid var(--edge); border-radius: 9px;
  font: inherit; outline: none;
}
select:focus, input[type=text]:focus { border-color: var(--accent); }
.segmented { display: flex; gap: 8px; flex-wrap: wrap; }
.segmented label {
  flex: 1 1 120px; cursor: pointer; position: relative;
}
.segmented input { position: absolute; opacity: 0; pointer-events: none; }
.segmented span {
  display: block; text-align: center; padding: 10px 12px;
  border: 1px solid var(--edge); border-radius: 9px;
  background: var(--bg-2); font-size: 13.5px; font-weight: 500;
}
.segmented input:checked + span {
  border-color: var(--accent); color: var(--accent);
  background: color-mix(in srgb, var(--accent) 12%, var(--bg-2));
}
.switch { display: flex; align-items: center; gap: 12px; cursor: pointer; }
.switch input { width: 18px; height: 18px; accent-color: var(--accent); }
.actions { display: flex; gap: 10px; align-items: center; margin-top: 8px; }
button, a.button {
  display: inline-block; padding: 10px 18px; border-radius: 9px;
  background: var(--accent); color: var(--accent-ink);
  border: 1px solid transparent; font: inherit; font-weight: 600;
  text-decoration: none; cursor: pointer;
}
button.ghost, a.button.ghost {
  background: transparent; color: var(--text); border-color: var(--edge);
}
button.ghost:hover, a.button.ghost:hover { border-color: var(--accent); }
button.danger, a.button.danger {
  background: transparent; color: var(--danger); border-color: var(--edge);
}
button.danger:hover, a.button.danger:hover { border-color: var(--danger); }
.notice {
  background: color-mix(in srgb, var(--ok) 14%, var(--panel));
  border: 1px solid color-mix(in srgb, var(--ok) 40%, var(--edge));
  color: var(--ok); padding: 11px 15px; border-radius: 9px; margin: 0 0 22px;
  font-size: 13.5px;
}
.card {
  background: var(--panel); border: 1px solid var(--edge);
  border-radius: var(--radius); padding: 20px 22px;
}
.card + .card { margin-top: 14px; }
.card h3 { margin: 0 0 6px; font-size: 15px; }
.card p { margin: 0; color: var(--muted); font-size: 13.5px; }

/* --- updates --- */
.update-head { display: flex; align-items: baseline; gap: 10px; flex-wrap: wrap; }
.update-head h3 { margin: 0; }
.badge {
  font-size: 11px; font-weight: 700; letter-spacing: .04em;
  text-transform: uppercase; padding: 3px 8px; border-radius: 999px;
}
.badge.ok { background: color-mix(in srgb, var(--ok) 18%, var(--panel)); color: var(--ok); }
.badge.new { background: color-mix(in srgb, var(--accent) 20%, var(--panel)); color: var(--accent); }
.badge.bad { background: color-mix(in srgb, var(--danger) 18%, var(--panel)); color: var(--danger); }
.badge.quiet { background: var(--panel-2); color: var(--muted); }
.update-note { margin: 10px 0 0 !important; }
.progress { height: 8px; border-radius: 999px; background: var(--bg-2); overflow: hidden; margin: 12px 0 6px; }
.progress > span { display: block; height: 100%; background: var(--accent); border-radius: 999px; }
.progress-label { color: var(--muted); font-size: 12.5px; }
ul.assets { list-style: none; margin: 14px 0 0; padding: 0; }
ul.assets li {
  border: 1px solid var(--edge); border-radius: 9px; margin-bottom: 8px;
  background: var(--bg-2);
}
ul.assets label {
  display: flex; gap: 12px; align-items: center; padding: 11px 14px; cursor: pointer;
}
ul.assets input { accent-color: var(--accent); flex: none; }
ul.assets .asset-name { font-weight: 600; font-size: 13.5px; }
ul.assets .asset-meta { margin-left: auto; color: var(--muted); font-size: 12.5px; flex: none; }
ul.assets .asset-kind {
  font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: .04em;
  color: var(--accent); background: color-mix(in srgb, var(--accent) 14%, var(--panel));
  padding: 2px 7px; border-radius: 999px; flex: none;
}
details.notes { margin-top: 14px; }
details.notes summary { color: var(--muted); cursor: pointer; font-size: 13.5px; }
pre.notes-body {
  white-space: pre-wrap; word-break: break-word; margin: 10px 0 0;
  background: var(--bg-2); border: 1px solid var(--edge); border-radius: 9px;
  padding: 12px 14px; font-size: 12.5px; color: var(--muted); max-height: 260px; overflow: auto;
}

/* --- about --- */
.about-hero { display: flex; gap: 20px; align-items: center; margin-bottom: 28px; }
.about-hero .mark { width: 76px; height: 76px; border-radius: 18px; flex: none; box-shadow: var(--shadow); }
.about-hero h1 { margin: 0 0 4px; font-size: 30px; letter-spacing: -0.03em; }
.about-hero p { margin: 0; color: var(--muted); }
dl.facts { display: grid; grid-template-columns: 150px 1fr; gap: 10px 18px; margin: 0; font-size: 14px; }
dl.facts dt { color: var(--muted); }
dl.facts dd { margin: 0; }

footer {
  max-width: 900px; margin: 0 auto; padding: 22px 28px 40px;
  color: var(--faint); font-size: 12px;
  border-top: 1px solid var(--edge-soft); margin-top: 40px;
}
footer a { color: var(--muted); text-decoration: none; }
footer a:hover { color: var(--accent); }
"#;

/// A row on the downloads page.
#[derive(Debug, Clone)]
pub struct DownloadRow {
    pub url: String,
    pub path: String,
    pub bytes: u64,
    pub done: bool,
}

/// Everything the pages need to render.
///
/// This owns its data rather than borrowing it: the store and download list
/// live behind mutexes, and a render must not hold those locks for its
/// lifetime.
pub struct PageData {
    pub store: Store,
    pub downloads: Vec<DownloadRow>,
    /// Number of open tabs, shown on the About page.
    pub tabs: usize,
    /// Set when the page was reached by an action that should be confirmed.
    pub notice: Option<String>,
    /// Where the release check stands.
    pub update: update::State,
}

/// Render the page for `route` (e.g. `"quakon://history"`).
pub fn render(route: &str, data: &PageData) -> String {
    let route = canonical_route(route);

    let (title, body) = match route.as_str() {
        r if r.eq_ignore_ascii_case(state::INTERNAL_HISTORY) => ("History", history(data)),
        r if r.eq_ignore_ascii_case(state::INTERNAL_BOOKMARKS) => ("Bookmarks", bookmarks(data)),
        r if r.eq_ignore_ascii_case(state::INTERNAL_DOWNLOADS) => ("Downloads", downloads(data)),
        r if r.eq_ignore_ascii_case(state::INTERNAL_SETTINGS) => ("Settings", settings(data)),
        r if r.eq_ignore_ascii_case(state::INTERNAL_ABOUT) => ("About", about(data)),
        _ => ("New Tab", home(data)),
    };

    shell(&route, title, &body, data)
}

/// Normalize any `quakon://` request into one of the canonical routes.
///
/// WebKit rewrites custom-protocol URLs: `quakon://home` arrives as host `home`
/// with path `/`, and `quakon://history/` keeps a trailing slash. Both must map
/// back to the same page.
pub fn canonical_route(uri: &str) -> String {
    let without_scheme = uri
        .strip_prefix("quakon://")
        .or_else(|| uri.strip_prefix("QUAKON://"))
        .unwrap_or(uri);

    let path = without_scheme
        .split(['?', '#'])
        .next()
        .unwrap_or(without_scheme);
    let segment = path.split('/').find(|s| !s.is_empty()).unwrap_or("home");

    format!("quakon://{}", segment.to_ascii_lowercase())
}

/// Apply a settings form submission. Returns `true` if anything changed.
pub fn apply_settings_query(store: &mut Store, query: &str) -> bool {
    let mut changed = false;

    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key, value) = match pair.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        let value = decode_form_value(value);

        match key {
            "reset" if value == "1" => {
                store.settings.reset();
                changed = true;
            }
            "clear" if value == "1" => {
                if !store.history.is_empty() {
                    store.clear_history();
                    changed = true;
                }
            }
            "engine" => {
                if let Ok(index) = value.trim().parse::<usize>() {
                    if index < state::SEARCH_ENGINES.len() && index != store.settings.search_engine
                    {
                        store.settings.search_engine = index;
                        changed = true;
                    }
                }
            }
            "new_tab" => {
                if let Some(page) = NewTabPage::from_key(value.trim()) {
                    if page != store.settings.new_tab {
                        store.settings.new_tab = page;
                        changed = true;
                    }
                }
            }
            "home" => {
                let home = value.trim();
                let home = if home.is_empty() {
                    state::INTERNAL_HOME
                } else {
                    home
                };
                if home != store.settings.homepage {
                    store.settings.homepage = home.to_string();
                    changed = true;
                }
            }
            // Checkboxes only submit when checked; `show_*` keys carry 0/1.
            "save_history" => {
                let on = value == "1";
                if on != store.settings.save_history {
                    store.settings.save_history = on;
                    changed = true;
                }
            }
            "show_tiles" => {
                let on = value == "1";
                if on != store.settings.show_tiles {
                    store.settings.show_tiles = on;
                    changed = true;
                }
            }
            _ => {}
        }
    }

    changed
}

/// Decode an `application/x-www-form-urlencoded` value: `+` is a space and
/// `%XX` escapes are resolved.
pub fn decode_form_value(value: &str) -> String {
    let spaced = value.replace('+', " ");
    percent_encoding::percent_decode_str(&spaced)
        .decode_utf8_lossy()
        .into_owned()
}

// ---------------------------------------------------------------------------
// Page bodies
// ---------------------------------------------------------------------------

fn home(data: &PageData) -> String {
    let store = &data.store;

    // The form submits straight to the chosen engine. No JavaScript: the
    // engine's own search URL is the form's action, and the query field is
    // named after the parameter that engine expects.
    let active = state::SEARCH_ENGINES
        .get(store.settings.search_engine)
        .unwrap_or(&state::SEARCH_ENGINES[state::DEFAULT_ENGINE]);

    let mut engines = String::new();
    for (index, engine) in state::SEARCH_ENGINES.iter().enumerate() {
        engines.push_str(&format!(
            "<option value=\"{index}\"{selected}>{name}</option>",
            selected = if index == store.settings.search_engine {
                " selected"
            } else {
                ""
            },
            name = esc(engine.name),
        ));
    }

    let shortcuts = if store.settings.show_tiles {
        let sites = store.top_sites(6);
        if sites.is_empty() {
            String::new()
        } else {
            let mut items = String::new();
            for site in sites {
                items.push_str(&format!(
                    "<a class=\"tile\" href=\"{href}\">\
<div class=\"glyph\">{initial}</div>\
<div class=\"body\"><span class=\"name\">{name}</span>\
<span class=\"sub\">{host}</span></div></a>",
                    href = esc(&site.url),
                    initial = esc(&initial_of(&site.title, &site.url)),
                    name = esc(&shorten(&site.title, 34)),
                    host = esc(&state::display_host(&site.url)),
                ));
            }
            format!("<h2>Frequently visited</h2><div class=\"tiles\">{items}</div>")
        }
    } else {
        String::new()
    };

    let mut explore = String::new();
    for (route, name, sub) in [
        (state::INTERNAL_HISTORY, "History", "Recently visited pages"),
        (state::INTERNAL_BOOKMARKS, "Bookmarks", "Pages you saved"),
        (state::INTERNAL_DOWNLOADS, "Downloads", "Files you fetched"),
        (state::INTERNAL_SETTINGS, "Settings", "Search, theme, privacy"),
    ] {
        explore.push_str(&nav_tile(route, name, sub));
    }

    format!(
        "<section class=\"hero\">{logo}\
<h1>Quakon<span class=\"dot\">.</span></h1>\
<p>A fast, lightweight browser for the open web.</p>\
<form class=\"searchbox\" action=\"{action}\" method=\"get\">\
<input type=\"search\" name=\"{param}\" placeholder=\"Search the web\" autocomplete=\"off\">\
<button type=\"submit\">Search</button></form>\
<p class=\"searchhint\">{engine} · change it in <a href=\"{settings}\">Settings</a></p>\
</section>\
{shortcuts}\
<h2>Explore</h2><div class=\"tiles\">{explore}</div>",
        logo = LOGO,
        action = esc(&search_action(active.template)),
        param = esc(&search_param(active.template)),
        engine = esc(active.name),
        settings = state::INTERNAL_SETTINGS,
    )
}

/// The URL a search form should post to: the engine template with its query
/// placeholder dropped.
fn search_action(template: &str) -> String {
    match template.split_once('=') {
        Some((prefix, _)) => format!("{prefix}="),
        None => template.replace("{}", ""),
    }
}

/// The query parameter name an engine's template expects (`q`, `search`, …).
fn search_param(template: &str) -> String {
    template
        .split(['?', '&'])
        .find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            value.contains("{}").then(|| key.to_string())
        })
        .unwrap_or_else(|| "q".to_string())
}

fn nav_tile(route: &str, name: &str, sub: &str) -> String {
    format!(
        "<a class=\"tile\" href=\"{href}\"><div class=\"glyph\">{initial}</div>\
<div class=\"body\"><span class=\"name\">{name}</span>\
<span class=\"sub\">{sub}</span></div></a>",
        href = route,
        initial = esc(&initial_of(name, name)),
        name = esc(name),
        sub = esc(sub),
    )
}

fn history(data: &PageData) -> String {
    let store = &data.store;
    let head = "<div class=\"page-head\"><h1>History</h1>\
<p>Pages you have visited, most recent first.</p></div>";

    if store.history.is_empty() {
        return format!(
            "{head}{empty_html}\
<p><a class=\"button\" href=\"{home}\">Start browsing</a></p>",
            home = state::INTERNAL_HOME,
            head = head,
            empty_html = empty(),
        );
    }

    let mut body = String::from("<ul class=\"rows\">");
    for entry in store.history.iter().take(500) {
        body.push_str(&row(
            &entry.url,
            &entry.title,
            &state::display_host(&entry.url),
            &timestamp_label(entry.visited_at),
        ));
    }
    body.push_str("</ul>");

    format!(
        "{head}\
<div class=\"actions\" style=\"margin-bottom:16px\">\
<a class=\"button danger\" href=\"{clear}\">Clear history</a></div>\
{body}",
        clear = "quakon://settings?clear=1",
    )
}

fn bookmarks(data: &PageData) -> String {
    let store = &data.store;
    let head = "<div class=\"page-head\"><h1>Bookmarks</h1>\
<p>Pages you saved with the star button.</p></div>";

    if store.bookmarks.is_empty() {
        return format!(
            "{head}{empty_html}\
<p>Press the <strong>☆</strong> in the toolbar to save a page.</p>",
            head = head,
            empty_html = empty(),
        );
    }

    let mut body = String::from("<ul class=\"rows\">");
    for bookmark in &store.bookmarks {
        body.push_str(&row(
            &bookmark.url,
            &bookmark.title,
            &state::display_host(&bookmark.url),
            "",
        ));
    }
    body.push_str("</ul>");

    format!("{head}{body}", head = head, body = body)
}

fn downloads(data: &PageData) -> String {
    let head = "<div class=\"page-head\"><h1>Downloads</h1>\
<p>Files fetched by this browser.</p></div>";

    if data.downloads.is_empty() {
        return format!("{head}{empty_html}", head = head, empty_html = empty());
    }

    let mut body = String::from("<ul class=\"rows\">");
    for row in data.downloads.iter().rev() {
        let status = if row.done {
            format_bytes(row.bytes)
        } else {
            "in progress…".to_string()
        };
        body.push_str(&format!(
            "<li><a href=\"{href}\">\
<span class=\"row-favicon\">↓</span>\
<span><span class=\"row-title\">{name}</span>\
<span class=\"row-meta\">{path}</span></span>\
<span class=\"row-time\">{status}</span></a></li>",
            href = esc(&row.url),
            name = esc(&file_name(&row.path)),
            path = esc(&row.path),
            status = esc(&status),
        ));
    }
    body.push_str("</ul>");

    format!("{head}{body}", head = head, body = body)
}

fn settings(data: &PageData) -> String {
    let store = &data.store;
    let settings = &store.settings;

    let notice = match &data.notice {
        Some(text) => format!("<p class=\"notice\">{}</p>", esc(text)),
        None => String::new(),
    };

    let mut engines = String::new();
    for (index, engine) in state::SEARCH_ENGINES.iter().enumerate() {
        engines.push_str(&format!(
            "<option value=\"{index}\"{selected}>{name}</option>",
            selected = if index == settings.search_engine {
                " selected"
            } else {
                ""
            },
            name = esc(engine.name),
        ));
    }

    let search = field(
        "Search engine",
        "Queries typed in the address bar use this engine.",
        &format!("<select name=\"engine\">{engines}</select>"),
    );

    let appearance = format!(
            "{}{}{}",
            field(
                "Home page",
                "Opened by the ⌂ button and when Quakon starts.",
                &format!(
                    "<input type=\"text\" name=\"home\" value=\"{}\" spellcheck=\"false\">",
                    esc(&settings.homepage)
                )
            ),
            field(
                "New tab",
                "What a freshly opened tab shows.",
                &segmented(
                    "new_tab",
                    NewTabPage::ALL
                        .iter()
                        .map(|p| (p.key(), p.label(), settings.new_tab == *p))
                        .collect()
                )
            ),
            field(
                "Home page shortcuts",
                "Show your frequently visited sites on the home page.",
                &checkbox("show_tiles", settings.show_tiles)
            ),
        );

    let privacy = field(
        "Browsing history",
        "When off, Quakon does not record the pages you visit.",
        &checkbox("save_history", settings.save_history),
    );

    format!(
        "<div class=\"page-head\"><h1>Settings</h1>\
<p>Choose how Quakon looks and behaves.</p></div>{notice}\
<form class=\"settings\" method=\"get\" action=\"quakon://settings\">\
{search}{appearance}{privacy}\
<div class=\"actions\"><button type=\"submit\">Save settings</button>\
<a class=\"button ghost\" href=\"{home}\">Cancel</a></div></form>\
<h2>Updates</h2>{updates}\
<h2>Your data</h2>{data_cards}",
        home = state::INTERNAL_HOME,
        updates = update_card(&data.update),
        data_cards = data_cards(data),
    )
}

/// How often a settings page reloads while a check or download runs.
const POLL_SECONDS: u32 = 2;

/// The update card on the settings page.
///
/// The page is server-rendered HTML with no scripts, so every action is an
/// ordinary link: checking, downloading the chosen asset, installing and
/// starting the new version. The install button is a link rather than a form
/// because it carries no data beyond which release the cached state holds.
fn update_card(state: &update::State) -> String {
    let current = VERSION;

    let (badge, headline, note) = match &state.status {
        Status::Idle => (
            "quiet",
            "Not checked yet".to_string(),
            "Quakon checks for a newer release when you open this page.".to_string(),
        ),
        Status::Checking => (
            "quiet",
            "Checking…".to_string(),
            "Asking GitHub for the latest release.".to_string(),
        ),
        Status::Failed { error, release } => (
            "bad",
            "Check failed".to_string(),
            match release {
                Some(_) => format!("{}. The packages below are still available.", esc(error)),
                None => esc(error),
            },
        ),
        Status::UpToDate(release) => (
            "ok",
            "Up to date".to_string(),
            format!(
                "Quakon {current} is the newest release ({latest}).",
                latest = esc(release.version())
            ),
        ),
        Status::Available(release) => (
            "new",
            format!("Version {} is available", esc(release.version())),
            format!(
                "You have {current}. Pick the package for this machine and download it.",
            ),
        ),
        Status::Downloading { asset, received, .. } => {
            let percent = received
                .saturating_mul(100)
                .checked_div(asset.size)
                .unwrap_or(0)
                .min(100);
            return format!(
                "<div class=\"card\"><div class=\"update-head\">\
<h3>Downloading</h3><span class=\"badge new\">in progress</span></div>\
<p class=\"update-note\">{name} · {done} of {total}</p>\
<div class=\"progress\"><span style=\"width:{percent}%\"></span></div>\
<p class=\"progress-label\">{percent}% — this page reloads itself when the download finishes.</p></div>",
                name = esc(&asset.name),
                done = format_bytes(*received),
                total = format_bytes(asset.size),
            );
        }
        Status::Downloaded { asset, path, .. } => return downloaded_card(asset, path, None),
        Status::InstallFailed {
            asset,
            path,
            error,
            release,
        } => {
            return downloaded_card(
                asset,
                path,
                Some(&format!(
                    "Could not install {version}: {error}",
                    version = release.version()
                )),
            );
        }
        Status::Installed { release } => (
            "ok",
            "Update installed".to_string(),
            format!(
                "Quakon {} is in place. Quit and start Quakon again to use it.",
                esc(release.version())
            ),
        ),
    };

    let mut actions = String::new();
    match &state.status {
        Status::Checking | Status::Downloading { .. } => {}
        Status::Available(release) => {
            actions.push_str(&assets_form(release));
        }
        _ => {
            actions.push_str(
                "<div class=\"actions\">\
<a class=\"button ghost\" href=\"quakon://settings?check=1\">Check again</a></div>",
            );
        }
    }

    let notes = match &state.status {
        Status::Available(release) | Status::UpToDate(release) => release_notes(release),
        _ => String::new(),
    };

    format!(
        "<div class=\"card\"><div class=\"update-head\">\
<h3>{headline}</h3><span class=\"badge {badge}\">\
{badge_text}</span></div>\
<p class=\"update-note\">{note}</p>{actions}{notes}</div>",
        badge_text = badge_label(badge),
    )
}

fn badge_label(class: &str) -> &'static str {
    match class {
        "ok" => "up to date",
        "new" => "new release",
        "bad" => "problem",
        _ => "pending",
    }
}

/// The package list with a Download button, for an available release.
fn assets_form(release: &update::Release) -> String {
    if release.assets.is_empty() {
        return format!(
            "<p class=\"update-note\">This release has no downloadable packages. \
See <a href=\"{url}\">the release page</a>.</p>",
            url = esc(&release.html_url),
        );
    }

    let preselected = update::default_asset(release).map(|asset| asset.name.clone());

    let mut items = String::new();
    for asset in &release.assets {
        let checked = if Some(&asset.name) == preselected.as_ref() {
            " checked"
        } else {
            ""
        };
        items.push_str(&format!(
            "<li><label><input type=\"radio\" name=\"asset\" value=\"{name}\"{checked}>\
<span class=\"asset-name\">{name}</span>\
<span class=\"asset-kind\">{kind}</span>\
<span class=\"asset-meta\">{size}</span></label></li>",
            name = esc(&asset.name),
            kind = asset.kind(),
            size = format_bytes(asset.size),
        ));
    }

    format!(
        "<form method=\"get\" action=\"quakon://settings\">\
<p class=\"update-note\">Packages in this release:</p>\
<ul class=\"assets\">{items}</ul>\
<div class=\"actions\"><button type=\"submit\">Download selected</button>\
<a class=\"button ghost\" href=\"{url}\">Release page</a></div></form>",
        url = esc(&release.html_url),
    )
}

/// A finished download: install it, or explain where it landed.
fn downloaded_card(asset: &update::Asset, path: &std::path::Path, error: Option<&str>) -> String {
    let installable = update::is_installable(path);
    let problem = match error {
        Some(text) => format!("<p class=\"update-note\"><span class=\"badge bad\">failed</span> {}</p>", esc(text)),
        None => String::new(),
    };

    let action = if installable {
        "<a class=\"button\" href=\"quakon://settings?install=1\">Install and restart</a>".to_string()
    } else {
        format!(
            "<p class=\"update-note\">Quakon cannot replace itself here. The download is at \
<code>{}</code> — move it over your current Quakon to finish.</p>",
            esc(&path.display().to_string())
        )
    };

    format!(
        "<div class=\"card\"><div class=\"update-head\"><h3>Downloaded {name}</h3>\
<span class=\"badge ok\">ready</span></div>\
<p class=\"update-note\">{size}, at <code>{path}</code>.</p>{problem}\
<div class=\"actions\">{action}</div></div>",
        name = esc(&asset.name),
        size = format_bytes(asset.size),
        path = esc(&path.display().to_string()),
    )
}

fn release_notes(release: &update::Release) -> String {
    let body = release.title();
    if body.trim().is_empty() {
        return String::new();
    }
    format!(
        "<details class=\"notes\"><summary>Release notes</summary>\
<pre class=\"notes-body\">{body}</pre></details>",
        body = esc(body),
    )
}

fn data_cards(data: &PageData) -> String {
    let store = &data.store;
    format!(
        "<div class=\"card\"><h3>History</h3>\
<p>{count} pages recorded. Clearing removes them permanently.</p>\
<div class=\"actions\"><a class=\"button danger\" href=\"quakon://settings?clear=1\">\
Clear history</a></div></div>\
<div class=\"card\"><h3>Reset settings</h3>\
<p>Restore every setting on this page to its default. History and bookmarks \
are kept.</p>\
<div class=\"actions\"><a class=\"button ghost\" href=\"quakon://settings?reset=1\">\
Reset to defaults</a></div></div>",
        count = store.history.len(),
    )
}

fn about(data: &PageData) -> String {
    format!(
        "<div class=\"about-hero\">{logo}\
<div><h1>Quakon</h1><p>Version {version} · a lightweight browser for the open web</p></div>\
</div>\
<div class=\"card\"><h3>What Quakon is</h3>\
<p>A small browser shell in Rust around the web engine your system already has. \
Quakon adds its own address bar, tabs, history, bookmarks, downloads and these \
internal pages.</p></div>\
<h2>Details</h2>\
<dl class=\"facts\">\
<dt>Version</dt><dd>{version}</dd>\
<dt>Rendering engine</dt><dd>{engine}</dd>\
<dt>User agent</dt><dd><code>{ua}</code></dd>\
<dt>Open tabs</dt><dd>{tabs}</dd>\
<dt>Pages in history</dt><dd>{history}</dd>\
<dt>Bookmarks</dt><dd>{bookmarks}</dd>\
</dl>",
        logo = LOGO,
        version = VERSION,
        engine = engine_name(),
        ua = esc(state::USER_AGENT),
        tabs = data.tabs,
        history = data.store.history.len(),
        bookmarks = data.store.bookmarks.len(),
    )
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn field(label: &str, hint: &str, control: &str) -> String {
    format!(
        "<div class=\"field\"><label>{label}</label>\
<span class=\"hint\">{hint}</span>{control}</div>",
        label = esc(label),
        hint = esc(hint),
        control = control,
    )
}

/// A radio group rendered as segmented buttons.
fn segmented(name: &str, options: Vec<(&str, &str, bool)>) -> String {
    let mut out = String::from("<div class=\"segmented\">");
    for (value, label, checked) in options {
        out.push_str(&format!(
            "<label><input type=\"radio\" name=\"{name}\" value=\"{value}\"{checked}>\
<span>{label}</span></label>",
            name = esc(name),
            value = esc(value),
            checked = if checked { " checked" } else { "" },
            label = esc(label),
        ));
    }
    out.push_str("</div>");
    out
}

/// A checkbox that always submits a value: an unchecked box sends nothing, so
/// a hidden `0` is sent first and a checked box appends `1` after it. The
/// parser keeps the last occurrence, so this needs no JavaScript.
fn checkbox(name: &str, checked: bool) -> String {
    format!(
        "<input type=\"hidden\" name=\"{name}\" value=\"0\">\
<label class=\"switch\"><input type=\"checkbox\" name=\"{name}\" value=\"1\"{checked}>\
<span>{label}</span></label>",
        name = esc(name),
        checked = if checked { " checked" } else { "" },
        label = if checked { "On" } else { "Off" },
    )
}

fn row(url: &str, title: &str, meta: &str, time: &str) -> String {
    let shown = if title.trim().is_empty() { url } else { title };
    format!(
        "<li><a href=\"{href}\">\
<span class=\"row-favicon\">{initial}</span>\
<span style=\"min-width:0\"><span class=\"row-title\">{title}</span>\
<span class=\"row-meta\">{meta}</span></span>\
<span class=\"row-time\">{time}</span></a></li>",
        href = esc(url),
        initial = esc(&initial_of(shown, url)),
        title = esc(&shorten(shown, 70)),
        meta = esc(meta),
        time = esc(time),
    )
}

fn empty() -> String {
    "<div class=\"empty\"><span class=\"big\">🦆</span>Nothing here yet.</div>".to_string()
}

fn initial_of(title: &str, url: &str) -> String {
    let source = if title.trim().is_empty() { url } else { title };
    let host = state::display_host(url);
    let candidate = if source.starts_with("http") || source == url {
        host
    } else {
        source.to_string()
    };
    candidate
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "•".to_string())
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

fn engine_name() -> &'static str {
    if cfg!(target_os = "linux") {
        "WebKitGTK"
    } else if cfg!(target_os = "windows") {
        "WebView2 (Edge)"
    } else {
        "WebKit"
    }
}

fn shell(route: &str, title: &str, body: &str, data: &PageData) -> String {
    // The internal pages carry no scripts, so a check or download in flight
    // is polled by reloading the document. The settings page is the only one
    // that shows update state, so only it needs the tag.
    let poll = if route.eq_ignore_ascii_case(state::INTERNAL_SETTINGS)
        && data.update.status.is_busy()
    {
        format!("<meta http-equiv=\"refresh\" content=\"{POLL_SECONDS}\">")
    } else {
        String::new()
    };

    format!(
        "<!doctype html><html lang=\"en\"><head>\
<meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
<meta name=\"color-scheme\" content=\"dark\">{poll}\
<title>{title} · Quakon</title><style>{style}</style></head>\
<body>{topbar}<main>{body}</main>\
<footer>Quakon {version} · <a href=\"{about}\">About</a> · \
<a href=\"{settings}\">Settings</a></footer></body></html>",
        title = esc(title),
        style = STYLE,
        topbar = topbar(route),
        body = body,
        version = VERSION,
        about = state::INTERNAL_ABOUT,
        settings = state::INTERNAL_SETTINGS,
    )
}

fn topbar(route: &str) -> String {
    let mut nav = String::new();
    for (href, label) in [
        (state::INTERNAL_HOME, "Home"),
        (state::INTERNAL_HISTORY, "History"),
        (state::INTERNAL_BOOKMARKS, "Bookmarks"),
        (state::INTERNAL_DOWNLOADS, "Downloads"),
        (state::INTERNAL_SETTINGS, "Settings"),
        (state::INTERNAL_ABOUT, "About"),
    ] {
        let active = if route.eq_ignore_ascii_case(href) {
            " class=\"active\""
        } else {
            ""
        };
        nav.push_str(&format!(
            "<a href=\"{href}\"{active}>{label}</a>",
            label = esc(label)
        ));
    }

    format!(
        "<header class=\"topbar\"><a class=\"brand\" href=\"{home}\">{logo}Quakon</a>\
<nav class=\"nav\">{nav}</nav></header>",
        home = state::INTERNAL_HOME,
        logo = LOGO,
    )
}

/// Minimal HTML escaping — these strings come from the web, so this matters.
fn esc(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Store;

    fn data(store: &Store, downloads: &[DownloadRow]) -> PageData {
        PageData {
            store: store.clone(),
            downloads: downloads.to_vec(),
            tabs: 1,
            notice: None,
            update: update::State::default(),
        }
    }

    #[test]
    fn escapes_html_from_untrusted_titles() {
        assert_eq!(
            esc("<script>alert(1)</script>"),
            "&lt;script&gt;alert(1)&lt;/script&gt;"
        );
    }

    #[test]
    fn history_page_escapes_titles() {
        let mut store = Store::default();
        store.visit("https://evil.test", "<img src=x onerror=alert(1)>");
        let html = render(state::INTERNAL_HISTORY, &data(&store, &[]));
        assert!(!html.contains("<img src=x"));
        assert!(html.contains("&lt;img"));
    }

    #[test]
    fn empty_states_render() {
        let store = Store::default();
        assert!(render(state::INTERNAL_HISTORY, &data(&store, &[])).contains("Nothing here"));
        assert!(render(state::INTERNAL_BOOKMARKS, &data(&store, &[])).contains("Nothing here"));
        assert!(render(state::INTERNAL_DOWNLOADS, &data(&store, &[])).contains("Nothing here"));
    }

    #[test]
    fn unknown_route_falls_back_to_home() {
        let store = Store::default();
        assert!(render("quakon://nope", &data(&store, &[])).contains("lightweight browser"));
    }

    #[test]
    fn canonical_route_handles_webkit_rewrites() {
        assert_eq!(canonical_route("quakon://home"), "quakon://home");
        assert_eq!(canonical_route("quakon://home/"), "quakon://home");
        assert_eq!(canonical_route("quakon://history/"), "quakon://history");
        assert_eq!(
            canonical_route("quakon://settings?engine=1"),
            "quakon://settings"
        );
        assert_eq!(canonical_route("quakon://about#top"), "quakon://about");
        assert_eq!(canonical_route("quakon://HISTORY"), "quakon://history");
        assert_eq!(canonical_route("history"), "quakon://history");
    }

    #[test]
    fn webkit_style_urls_render_the_right_page() {
        let store = Store::default();
        assert!(render("quakon://history/", &data(&store, &[])).contains("History"));
        assert!(render("quakon://settings/", &data(&store, &[])).contains("Settings"));
        assert!(render("quakon://about/", &data(&store, &[])).contains("Version"));
    }

    #[test]
    fn settings_query_updates_every_field() {
        let mut store = Store::default();
        assert!(apply_settings_query(
            &mut store,
            "engine=2&new_tab=blank&home=https%3A%2F%2Fexample.com\
&save_history=0&show_tiles=0"
        ));
        assert_eq!(store.settings.search_engine, 2);
        assert_eq!(store.settings.new_tab, NewTabPage::Blank);
        assert_eq!(store.settings.homepage, "https://example.com");
        assert!(!store.settings.save_history);
        assert!(!store.settings.show_tiles);
    }

    #[test]
    fn settings_query_rejects_out_of_range_engine() {
        let mut store = Store::default();
        assert!(!apply_settings_query(&mut store, "engine=99"));
        assert_eq!(store.settings.search_engine, state::DEFAULT_ENGINE);
    }

    #[test]
    fn unknown_settings_keys_are_ignored() {
        let mut store = Store::default();
        assert!(!apply_settings_query(&mut store, "theme=neon"));
        assert!(!apply_settings_query(&mut store, "nonsense=1"));
    }

    #[test]
    fn blank_homepage_falls_back_to_home_page() {
        let mut store = Store::default();
        store.settings.homepage = "https://example.com".into();
        assert!(apply_settings_query(&mut store, "home=%20%20"));
        assert_eq!(store.settings.homepage, state::INTERNAL_HOME);
    }

    #[test]
    fn plus_decodes_to_space_in_homepage() {
        let mut store = Store::default();
        apply_settings_query(&mut store, "home=a+b");
        assert_eq!(store.settings.homepage, "a b");
    }

    #[test]
    fn unchecked_checkbox_sends_zero() {
        // An unchecked box submits only the hidden `0`.
        let mut store = Store::default();
        assert!(apply_settings_query(&mut store, "save_history=0"));
        assert!(!store.settings.save_history);

        // A checked box submits `0` then `1`; the last value wins.
        let mut store = Store::default();
        store.settings.save_history = false;
        assert!(apply_settings_query(
            &mut store,
            "save_history=0&save_history=1"
        ));
        assert!(store.settings.save_history);
    }

    #[test]
    fn checkbox_renders_hidden_zero_before_input() {
        let store = Store::default();
        let html = render(state::INTERNAL_SETTINGS, &data(&store, &[]));
        assert!(html.contains("type=\"hidden\" name=\"save_history\" value=\"0\""));
    }

    #[test]
    fn clear_query_wipes_history() {
        let mut store = Store::default();
        store.visit("https://a.test", "A");
        assert!(apply_settings_query(&mut store, "clear=1"));
        assert!(store.history.is_empty());
    }

    #[test]
    fn reset_restores_defaults_but_keeps_history() {
        let mut store = Store::default();
        store.visit("https://a.test", "A");
        store.settings.search_engine = 3;

        assert!(apply_settings_query(&mut store, "reset=1"));
        assert_eq!(store.settings.search_engine, state::DEFAULT_ENGINE);
        assert_eq!(store.history.len(), 1);
    }

    #[test]
    fn settings_page_reflects_saved_values() {
        let mut store = Store::default();
        store.settings.search_engine = 1;
        let html = render(state::INTERNAL_SETTINGS, &data(&store, &[]));
        assert!(html.contains("value=\"1\" selected"));
        assert!(html.contains("name=\"new_tab\""));
    }

    #[test]
    fn pages_declare_a_dark_color_scheme() {
        // The chrome is dark-only, so the pages must tell the engine so.
        let store = Store::default();
        let html = render(state::INTERNAL_HOME, &data(&store, &[]));
        assert!(html.contains("<meta name=\"color-scheme\" content=\"dark\">"));
        assert!(!html.contains("theme-light"));
    }

    #[test]
    fn settings_lists_every_engine() {
        let store = Store::default();
        let html = render(state::INTERNAL_SETTINGS, &data(&store, &[]));
        for engine in state::SEARCH_ENGINES {
            assert!(html.contains(engine.name));
        }
    }

    #[test]
    fn home_lists_internal_pages_and_engines() {
        let store = Store::default();
        let html = render(state::INTERNAL_HOME, &data(&store, &[]));
        for route in state::INTERNAL_ROUTES {
            if *route == state::INTERNAL_HOME {
                continue;
            }
            assert!(html.contains(route), "home page should link to {route}");
        }
        assert!(html.contains("DuckDuckGo"));
    }

    #[test]
    fn home_shows_frequent_sites_unless_disabled() {
        let mut store = Store::default();
        store.visit("https://favourite.test", "Favourite");

        let html = render(state::INTERNAL_HOME, &data(&store, &[]));
        assert!(html.contains("Frequently visited"));
        assert!(html.contains("favourite.test"));

        store.settings.show_tiles = false;
        let html = render(state::INTERNAL_HOME, &data(&store, &[]));
        assert!(!html.contains("Frequently visited"));
    }

    #[test]
    fn downloads_page_lists_finished_downloads() {
        let store = Store::default();
        let rows = vec![DownloadRow {
            url: "https://example.test/file.bin".into(),
            path: "/tmp/file.bin".into(),
            bytes: 2048,
            done: true,
        }];
        let html = render(state::INTERNAL_DOWNLOADS, &data(&store, &rows));
        assert!(html.contains("file.bin"));
        assert!(html.contains("2.0 KB"));
    }

    #[test]
    fn notice_is_escaped() {
        let store = Store::default();
        let mut page = data(&store, &[]);
        page.notice = Some("<b>hi</b>".to_string());
        let html = render(state::INTERNAL_SETTINGS, &page);
        assert!(!html.contains("<b>hi</b>"));
        assert!(html.contains("&lt;b&gt;"));
    }

    #[test]
    fn shorten_handles_unicode() {
        assert_eq!(shorten("héllo", 10), "héllo");
        assert_eq!(shorten("héllo", 3), "hé…");
    }

    #[test]
    fn update_card_offers_the_packages_that_exist() {
        let release = update::Release {
            tag_name: "v9.9.9".into(),
            name: "Quackon v9.9.9 Beta".into(),
            html_url: "https://example.test/r".into(),
            prerelease: true,
            draft: false,
            published_at: None,
            assets: vec![
                update::Asset {
                    name: "quakon-Linux".into(),
                    size: 1024,
                    browser_download_url: "https://example.test/linux".into(),
                    digest: None,
                },
                update::Asset {
                    name: "quakon-Windows.zip".into(),
                    size: 2048,
                    browser_download_url: "https://example.test/win".into(),
                    digest: None,
                },
            ],
        };

        let store = Store::default();
        let mut page = data(&store, &[]);
        page.update = update::State {
            status: Status::Available(release.clone()),
            checked_at: 1,
        };
        let html = render(state::INTERNAL_SETTINGS, &page);

        // Every package is offered by name, with its size, in a form that
        // submits the chosen one.
        assert!(html.contains("9.9.9"), "the version is shown");
        assert!(html.contains("quakon-Linux"));
        assert!(html.contains("quakon-Windows.zip"));
        assert!(html.contains("1.0 KB"));
        assert!(html.contains("name=\"asset\""));
        assert!(html.contains("Download selected"));

        // The running platform's own package is preselected.
        let current = update::platform_asset_name();
        let preselected = html
            .split("name=\"asset\" value=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next());
        assert_eq!(preselected, Some(current));
    }

    #[test]
    fn update_card_shows_an_error_and_lets_the_user_retry() {
        let store = Store::default();
        let mut page = data(&store, &[]);
        page.update = update::State {
            status: Status::Failed {
                error: "GitHub is down".into(),
                release: None,
            },
            checked_at: 1,
        };
        let html = render(state::INTERNAL_SETTINGS, &page);
        assert!(html.contains("GitHub is down"));
        assert!(html.contains("check=1"), "a retry link is offered");
    }

    #[test]
    fn a_busy_check_makes_the_page_poll_itself() {
        let store = Store::default();
        let mut page = data(&store, &[]);
        page.update = update::State {
            status: Status::Checking,
            checked_at: 1,
        };
        let html = render(state::INTERNAL_SETTINGS, &page);
        assert!(html.contains("http-equiv=\"refresh\""));

        // Other pages never poll, and an idle settings page does not either.
        assert!(!render(state::INTERNAL_HOME, &page).contains("http-equiv"));
        page.update.status = Status::Idle;
        assert!(!render(state::INTERNAL_SETTINGS, &page).contains("http-equiv"));
    }

    #[test]
    fn an_unwritable_staging_path_explains_where_the_download_landed() {
        let store = Store::default();
        let mut page = data(&store, &[]);
        page.update = update::State {
            status: Status::Downloaded {
                release: update::Release {
                    tag_name: "v9.9.9".into(),
                    name: "v9.9.9".into(),
                    html_url: String::new(),
                    prerelease: true,
                    draft: false,
                    published_at: None,
                    assets: Vec::new(),
                },
                asset: update::Asset {
                    name: "quakon-Linux".into(),
                    size: 4096,
                    browser_download_url: String::new(),
                    digest: None,
                },
                path: std::path::PathBuf::from("/home/someone/.local/share/quakon/updates/quakon-Linux.new"),
            },
            checked_at: 1,
        };
        let html = render(state::INTERNAL_SETTINGS, &page);
        // The path is not the executable's directory, so no in-place install.
        assert!(html.contains("cannot replace itself"));
        assert!(html.contains("quakon-Linux.new"));
    }

    #[test]
    fn initial_comes_from_host_or_title() {
        assert_eq!(
            initial_of("https://example.com/x", "https://example.com/x"),
            "E"
        );
        assert_eq!(initial_of("Example Domain", "https://example.com"), "E");
        assert_eq!(initial_of("", ""), "•");
    }
}
