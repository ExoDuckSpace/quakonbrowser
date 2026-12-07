//! Quakon — a lightweight browser for the open web.
//!
//! Rendering is done by the platform's own engine (WebKitGTK on Linux,
//! WebView2 on Windows, WKWebView on macOS); Quakon provides the window,
//! tabs, toolbar, internal pages, address-bar resolution and persistent
//! history/bookmarks.

mod browser;
mod actions;
// The ad blocker talks to WebKitGTK's native content-filter engine.
#[cfg(target_os = "linux")]
mod adblock;
// The GTK menu widgets; the menu contents themselves live in `actions.rs`.
#[cfg(target_os = "linux")]
mod menu;
mod pages;
mod state;
mod storage;
// The HTML chrome for Windows and macOS, drawn by a dedicated WebView. It is
// plain strings, so it compiles everywhere and its tests run here too.
#[cfg_attr(target_os = "linux", allow(dead_code))]
mod chrome;
// The native menu bar macOS needs for ⌘C/⌘V/⌘Q to reach the web view at all.
#[cfg(target_os = "macos")]
mod mac_menu;
mod update;

use std::sync::Arc;

use crate::browser::Shared;
use crate::storage::Store;

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();

    // An update leaves the previous binary as `<name>.old`; remove it now that
    // the new one is the one running.
    update::cleanup_old_binary();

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
        // `--check-update` asks GitHub for the newest release and prints what
        // an update would offer, without opening a window.
        if flag == "--check-update" {
            match update::fetch_latest() {
                Ok(release) => {
                    println!("newest release: {} ({})", release.version(), release.title());
                    println!(
                        "running:        {}{}",
                        update::CURRENT,
                        if update::is_newer(release.version(), update::CURRENT) {
                            " — an update is available"
                        } else {
                            " — up to date"
                        }
                    );
                    for asset in &release.assets {
                        println!(
                            "  {:<28} {:>10}  {}",
                            asset.name,
                            storage::format_bytes(asset.size),
                            asset.kind()
                        );
                    }
                }
                Err(error) => {
                    eprintln!("update check failed: {error}");
                    std::process::exit(1);
                }
            }
            return;
        }
        // `--download-update [asset]` fetches a release package to the staging
        // path and prints where it landed — the same code the settings page
        // runs, without needing a display.
        if flag == "--download-update" {
            let wanted = args
                .next()
                .unwrap_or_else(|| update::platform_asset_name().to_string());
            match update::fetch_latest() {
                Ok(release) => match update::asset_named(&release, &wanted) {
                    Some(asset) => {
                        let target = update::staging_path(asset);
                        println!("downloading {} to {}", asset.name, target.display());
                        let result = update::download(asset, &target, |done| {
                            eprintln!(
                                "  {} of {}",
                                storage::format_bytes(done),
                                storage::format_bytes(asset.size)
                            );
                        });
                        match result {
                            Ok(()) => {
                                println!("ok — {} at {}", asset.name, target.display());
                                println!(
                                    "installable in place: {}",
                                    update::is_installable(&target)
                                );
                            }
                            Err(error) => {
                                eprintln!("download failed: {error}");
                                std::process::exit(1);
                            }
                        }
                    }
                    None => {
                        eprintln!("release {} has no asset named {wanted}", release.version());
                        std::process::exit(1);
                    }
                },
                Err(error) => {
                    eprintln!("update check failed: {error}");
                    std::process::exit(1);
                }
            }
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
