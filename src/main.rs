//! Quakon — a lightweight browser for the open web.
//!
//! Rendering is done by the platform's own engine (WebKitGTK on Linux,
//! WebView2 on Windows, WKWebView on macOS); Quakon provides the window,
//! tabs, toolbar, internal pages, address-bar resolution and persistent
//! history/bookmarks.

mod browser;
// The ad blocker talks to WebKitGTK's native content-filter engine.
#[cfg(target_os = "linux")]
mod adblock;
// The menu widgets are GTK. Other platforms build their own chrome.
#[cfg(target_os = "linux")]
mod menu;
mod pages;
mod state;
mod storage;

use std::sync::Arc;

use crate::browser::Shared;
use crate::storage::Store;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    let store = Store::load();

    // `--dump <route>` writes an internal page to stdout, for testing the
    // markup without a display.
    let mut args = std::env::args().skip(1);
    let first = args.next();
    if let Some(flag) = &first {
        if flag == "--dump" || flag == "--render" {
            let route = args.next().unwrap_or_else(|| state::INTERNAL_HOME.to_string());
            let shared = Shared::new(store);
            print!("{}", shared.render_page(&pages::canonical_route(&route), None));
            return;
        }
    }

    // Anything else on the command line is treated as an address or search.
    let initial = match first {
        Some(arg) => state::resolve_input(&arg, store.settings.search_engine),
        None => match store.settings.new_tab {
            state::NewTabPage::Blank => "about:blank".to_string(),
            state::NewTabPage::Home => store.settings.homepage.clone(),
        },
    };

    let shared = Arc::new(Shared::new(store));

    if let Err(error) = browser::run(Arc::clone(&shared), initial) {
        eprintln!("Quakon could not start: {error}");
        std::process::exit(1);
    }

    // Persist on the way out.
    shared.save();
}
