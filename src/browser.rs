//! Platform glue: window, tabs, toolbar and the embedded WebView.
//!
//! Linux uses GTK3 + the system WebKitGTK. Windows/macOS use tao + wry with the
//! same `wry` API. Every tab shares one `WebContext`, so cookies and sessions
//! are common across tabs, as in any browser.

use std::sync::{Arc, Mutex, MutexGuard};

#[cfg(target_os = "linux")]
use crate::adblock;
#[cfg(target_os = "linux")]
use crate::menu;
use crate::pages::{self, DownloadRow, PageData};
use crate::state;
use crate::storage::Store;
use crate::update;

/// Shared application state the chrome and the page callbacks both touch.
///
/// `wry`'s custom-protocol handler must be `Send + Sync`, so this is an `Arc`
/// with `Mutex` fields.
pub struct Shared {
    store: Mutex<Store>,
    downloads: Mutex<Vec<DownloadRow>>,
    /// Number of open tabs, shown on the About page.
    tabs: Mutex<usize>,
    /// One-shot requests from a page or the chrome to the window.
    ///
    /// Used by the GTK backend and by tests; the tao backend turns
    /// `window.open()` into a tab through its own event channel.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    open_tab: Mutex<Option<String>>,
    /// Hosts where the ad blocker is switched off for this session.
    ///
    /// Deliberately not saved: the toggle is meant to be temporary, so a fresh
    /// start always blocks again. Linux-only: no other engine exposes a content
    /// filter here, so the portable backend never touches it.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    adblock_off: Mutex<Vec<String>>,
    /// Where the release check and download stand, for the settings page.
    update: Mutex<update::State>,
    /// Set when an open settings page should re-fetch itself.
    reload: Mutex<bool>,
    /// Wakes the event loop when the reload flag is set, where a backend can.
    reload_notify: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}
impl Shared {
    pub fn new(store: Store) -> Self {
        Self {
            store: Mutex::new(store),
            downloads: Mutex::new(Vec::new()),
            tabs: Mutex::new(1),
            open_tab: Mutex::new(None),
            adblock_off: Mutex::new(Vec::new()),
            update: Mutex::new(update::State::default()),
            reload: Mutex::new(false),
            reload_notify: Mutex::new(None),
        }
    }

    /// Is the ad blocker on for `host`?
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn adblock_on(&self, host: &str) -> bool {
        !self
            .adblock_off
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|off| off == host)
    }

    /// Turn the ad blocker on or off for `host`, for this session only.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn set_adblock(&self, host: &str, on: bool) {
        let mut off = self.adblock_off.lock().unwrap_or_else(|e| e.into_inner());
        off.retain(|h| h != host);
        if !on {
            off.push(host.to_string());
        }
    }

    /// Take the store lock, ignoring poisoning: a panic elsewhere should not
    /// take the whole browser down.
    pub fn lock_store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn lock_downloads(&self) -> MutexGuard<'_, Vec<DownloadRow>> {
        self.downloads.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Persist the store, logging (not propagating) failures.
    pub fn save(&self) {
        if let Err(error) = self.lock_store().save() {
            log::warn!("Could not save browsing data: {error}");
        }
    }

    pub fn set_tab_count(&self, count: usize) {
        *self.tabs.lock().unwrap_or_else(|e| e.into_inner()) = count;
    }

    /// Take a pending "open this in a new tab" request, if any.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn take_open_tab(&self) -> Option<String> {
        self.open_tab
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn request_open_tab(&self, url: String) {
        *self.open_tab.lock().unwrap_or_else(|e| e.into_inner()) = Some(url);
    }

    /// Build the data the internal pages render from.
    pub fn page_data(&self, notice: Option<&str>) -> PageData {
        PageData {
            store: (*self.lock_store()).clone(),
            downloads: (*self.lock_downloads()).clone(),
            tabs: *self.tabs.lock().unwrap_or_else(|e| e.into_inner()),
            notice: notice.map(str::to_string),
            update: self.update_state(),
        }
    }

    /// Render an internal page.
    pub fn render_page(&self, route: &str, notice: Option<&str>) -> String {
        let data = self.page_data(notice);
        pages::render(route, &data)
    }

    /// Record a finished page load in history.
    pub fn record_visit(&self, url: &str, title: &str) {
        if url.is_empty() || url.starts_with("quakon://") {
            return;
        }
        let title = if title.trim().is_empty() { url } else { title };
        self.lock_store().visit(url, title);
        // Persist per navigation so history survives a crash, not just a
        // clean exit.
        self.save();
    }

    /// Attach a late-arriving page title to the history row for `url`.
    pub fn retitle(&self, url: &str, title: &str) {
        if url.is_empty() || url.starts_with("quakon://") || title.trim().is_empty() {
            return;
        }
        if self.lock_store().retitle(url, title) {
            self.save();
        }
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.lock_store().is_bookmarked(url)
    }

    pub fn new_tab_url(&self) -> String {
        let store = self.lock_store();
        match store.settings.new_tab {
            state::NewTabPage::Home => store.settings.homepage.clone(),
            state::NewTabPage::Blank => "about:blank".to_string(),
        }
    }

    // -----------------------------------------------------------------------
    // Updates
    // -----------------------------------------------------------------------

    /// Take the update lock, ignoring poisoning.
    pub fn lock_update(&self) -> MutexGuard<'_, update::State> {
        self.update.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The update state, as the settings page renders it.
    pub fn update_state(&self) -> update::State {
        self.lock_update().clone()
    }

    /// Run a release check on a background thread, then call `after` on it.
    ///
    /// The callback runs on the worker, not the UI thread, so it must be
    /// thread-safe. Each frontend uses it to refresh the settings page from
    /// wherever that is allowed.
    pub fn spawn_update_check(self: &Arc<Self>, force: bool, after: impl FnOnce(&Shared) + Send + 'static) {
        if !self.lock_update().needs_check(force) {
            return;
        }
        *self.lock_update() = update::State {
            status: update::Status::Checking,
            checked_at: update::now(),
        };

        let shared = Arc::clone(self);
        std::thread::spawn(move || {
            let result = update::fetch_latest();
            let mut state = shared.lock_update();
            let checked_at = update::now();
            state.checked_at = checked_at;
            state.status = match result {
                Ok(release) => {
                    if update::is_newer(release.version(), update::CURRENT) {
                        update::Status::Available(release)
                    } else {
                        update::Status::UpToDate(release)
                    }
                }
                Err(error) => update::Status::Failed {
                    error,
                    release: None,
                },
            };
            drop(state);
            shared.notify_settings_pages();
            after(&shared);
        });
    }

    /// Ask every open settings page to re-fetch itself.
    ///
    /// Two mechanisms, because the frontends differ: the reload flag is polled
    /// by the GTK timer, and the notifier (when a backend installs one) lets
    /// the tao/macOS loop be woken straight away.
    fn notify_settings_pages(&self) {
        let mut reload = self.reload.lock().unwrap_or_else(|e| e.into_inner());
        *reload = true;
        drop(reload);

        let notify = self
            .reload_notify
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(notify) = notify {
            notify();
        }
    }

    /// Install the callback that wakes the event loop for a settings reload.
    ///
    /// Called once by the tao backend, whose loop sleeps until an event
    /// arrives; the GTK backend polls [`take_settings_reload`] instead.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn set_reload_notifier(&self, notify: impl Fn() + Send + Sync + 'static) {
        *self
            .reload_notify
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(notify));
    }

    /// Take a pending "reload the settings page" request.
    ///
    /// The frontends poll this from their own event loop and reload the view
    /// when a check or download has moved the state forward.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn take_settings_reload(&self) -> bool {
        std::mem::take(&mut *self.reload.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The settings page has been served: start a check if one is due.
    pub fn settings_page_opened(self: &Arc<Self>, force: bool) {
        self.spawn_update_check(force, |_| {});
    }

    /// Download `asset` from `release` to the staging path, then call `after`.
    ///
    /// `asset` is the *name* rather than the value: it comes from the settings
    /// form, and the matching asset is looked up in the cached release so the
    /// page cannot make us download an arbitrary URL.
    pub fn spawn_update_download(
        self: &Arc<Self>,
        asset_name: String,
        after: impl FnOnce(&Shared) + Send + 'static,
    ) {
        let release = {
            let state = self.lock_update();
            match state.status.release() {
                Some(release) => release.clone(),
                None => return,
            }
        };
        let Some(asset) = update::asset_named(&release, &asset_name).cloned() else {
            return;
        };

        *self.lock_update() = update::State {
            status: update::Status::Downloading {
                release: release.clone(),
                asset: asset.clone(),
                received: 0,
            },
            checked_at: update::now(),
        };

        let shared = Arc::clone(self);
        std::thread::spawn(move || {
            let target = update::staging_path(&asset);
            let progress_shared = Arc::clone(&shared);
            let progress_release = release.clone();
            let progress_asset = asset.clone();

            let result = update::download(&asset, &target, move |received| {
                *progress_shared.lock_update() = update::State {
                    status: update::Status::Downloading {
                        release: progress_release.clone(),
                        asset: progress_asset.clone(),
                        received,
                    },
                    checked_at: update::now(),
                };
            });

            let mut state = shared.lock_update();
            state.checked_at = update::now();
            state.status = match result {
                Ok(()) => update::Status::Downloaded {
                    release,
                    asset,
                    path: target,
                },
                Err(error) => update::Status::Failed {
                    error,
                    release: Some(release),
                },
            };
            drop(state);
            shared.notify_settings_pages();
            after(&shared);
        });
    }

    /// Replace the running executable with the staged download, then call `after`.
    ///
    /// Fast enough to stay on the caller's thread; the frontends call it from
    /// a menu action or a form submission.
    pub fn install_update(&self) -> bool {
        let (release, asset, path) = {
            let state = self.lock_update();
            match &state.status {
                update::Status::Downloaded {
                    release,
                    asset,
                    path,
                } => (release.clone(), asset.clone(), path.clone()),
                _ => return false,
            }
        };

        match update::install(&path) {
            Ok(_) => {
                self.lock_update().status = update::Status::Installed { release };
                true
            }
            Err(error) => {
                self.lock_update().status = update::Status::InstallFailed {
                    release,
                    asset,
                    path,
                    error,
                };
                false
            }
        }
    }
}

/// Serve a `quakon://` request: apply any settings submission, then render.
fn internal_response(uri: &str, shared: &Arc<Shared>) -> String {
    let route = pages::canonical_route(uri);

    if route.eq_ignore_ascii_case(state::INTERNAL_SETTINGS) {
        let mut force = false;
        let mut asset = None;

        if let Some((_, query)) = uri.split_once('?') {
            let query = query.split('#').next().unwrap_or(query);
            let has = |needle: &str| query.split('&').any(|pair| pair == needle);

            // Update actions first: they read fields the settings parser keeps
            // ignoring, and a download must not be mistaken for a form save.
            asset = form_value(query, "asset").map(|value| pages::decode_form_value(&value));
            force = has("check=1");

            if has("install=1") {
                shared.install_update();
                shared.save();
            }

            // `install=1` already ran the install above; don't also apply the
            // settings form, which would re-stage the same asset.
            if !has("install=1") && pages::apply_settings_query(&mut shared.lock_store(), query) {
                shared.save();
            }

            if has("clear=1") {
                return shared.render_page(state::INTERNAL_SETTINGS, Some("History cleared."));
            }
            if has("reset=1") {
                return shared.render_page(
                    state::INTERNAL_SETTINGS,
                    Some("Settings restored to their defaults."),
                );
            }
        }

        // Opening (or reloading) the settings page is what triggers a check.
        shared.settings_page_opened(force);
        if let Some(name) = asset {
            shared.spawn_update_download(name, |_| {});
        }
    }

    shared.render_page(&route, None)
}

/// The first value for `key` in an `a=1&b=2` query, still percent-encoded.
fn form_value(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=')?;
        (name == key).then(|| value.split('#').next().unwrap_or(value).to_string())
    })
}

/// Record a finished download so `quakon://downloads` can list it.
fn note_download(shared: &Shared, url: String, path: Option<std::path::PathBuf>, ok: bool) {
    if !ok {
        return;
    }
    let Some(path) = path else { return };
    let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    shared.lock_downloads().push(DownloadRow {
        url,
        path: path.to_string_lossy().into_owned(),
        bytes,
        done: true,
    });
}

// ---------------------------------------------------------------------------
// Linux: GTK3 + WebKitGTK via wry
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use gtk::prelude::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use webkit2gtk::{FaviconDatabaseExt, WebContextExt, WebViewExt};
    use wry::{PageLoadEvent, WebViewBuilderExtUnix};

    /// Convert a favicon `cairo::Surface` into a square `Pixbuf`.
    ///
    /// `gtk` 0.19's `Pixbuf` has no `from_surface`, so the surface is painted
    /// onto a pixbuf of the requested size.
    fn surface_to_pixbuf(
        surface: &gtk::cairo::Surface,
        size: i32,
    ) -> Option<gtk::gdk_pixbuf::Pixbuf> {
        use gtk::gdk::prelude::*;

        // Read the source size, then paint the whole favicon into a pixbuf of
        // that size and scale it down — `Surface` itself has no size accessor,
        // but a mapped image surface does.
        let (width, height) = {
            let image = surface.map_to_image(None).ok()?;
            (image.width(), image.height())
        };
        if width <= 0 || height <= 0 {
            return None;
        }

        let pixbuf = gtk::gdk_pixbuf::Pixbuf::new(
            gtk::gdk_pixbuf::Colorspace::Rgb,
            true,
            8,
            width,
            height,
        )?;
        let target = pixbuf.create_surface::<gtk::gdk::Window>(1, None)?;

        let context = gtk::cairo::Context::new(&target).ok()?;
        context.set_source_surface(surface, 0.0, 0.0).ok()?;
        context.paint().ok()?;
        drop(context);

        pixbuf
            .scale_simple(size, size, gtk::gdk_pixbuf::InterpType::Bilinear)
            .or(Some(pixbuf))
    }

    /// Find the `WebKitWebView` inside a container.
    ///
    /// `wry` wraps it in its own container widgets and exposes no accessor, but
    /// favicons live on the WebKit widget, so the tree is walked once.
    fn find_webkit_view(widget: &gtk::Widget) -> Option<webkit2gtk::WebView> {
        if let Some(view) = widget.downcast_ref::<webkit2gtk::WebView>() {
            return Some(view.clone());
        }
        if let Some(container) = widget.downcast_ref::<gtk::Container>() {
            for child in container.children() {
                if let Some(found) = find_webkit_view(&child) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// The little square at the left of a tab: a site's favicon when it has
    /// one, otherwise a letter badge.
    #[derive(Clone)]
    struct Badge {
        stack: gtk::Stack,
        icon: gtk::Image,
        letter: gtk::Label,
    }

    impl Badge {
        fn new() -> Self {
            let icon = gtk::Image::new();
            let letter = gtk::Label::new(None);
            letter.style_context().add_class("badge-letter");

            let stack = gtk::Stack::new();
            stack.set_transition_type(gtk::StackTransitionType::None);
            stack.add_named(&letter, "letter");
            stack.add_named(&icon, "icon");
            stack.set_visible_child_name("letter");
            stack.style_context().add_class("badge");

            Self {
                stack,
                icon,
                letter,
            }
        }

        fn widget(&self) -> &gtk::Stack {
            &self.stack
        }

        /// Show `text`'s first letter.
        fn show_letter(&self, text: &str) {
            self.letter.set_text(&tab_initial(text));
            self.stack.set_visible_child_name("letter");
        }

        /// Ask the favicon database for `page_url`'s icon.
        fn load(&self, view: &webkit2gtk::WebView, page_url: &str, fallback: &str) {
            self.show_letter(fallback);

            let Some(context) = view.context() else { return };
            let Some(database) = context.favicon_database() else {
                return;
            };

            let this = self.clone();
            let fallback = fallback.to_string();
            database.favicon(page_url, None::<&gtk::gio::Cancellable>, move |result| {
                let Ok(surface) = result else { return };
                let Some(pixbuf) = surface_to_pixbuf(&surface, 16) else {
                    this.show_letter(&fallback);
                    return;
                };
                this.icon.set_from_pixbuf(Some(&pixbuf));
                this.stack.set_visible_child_name("icon");
            });
        }
    }

    /// Per-tab title and URL, updated by the engine's callbacks.
    #[derive(Default)]
    struct TabInfo {
        title: String,
        url: String,
    }

    impl TabInfo {
        /// What the tab strip shows: the page title, else the host while the
        /// page is still loading, else a generic label.
        fn strip_label(&self) -> String {
            if !self.title.trim().is_empty() {
                self.title.clone()
            } else if !self.url.is_empty() && !self.url.starts_with("quakon://") {
                state::display_host(&self.url)
            } else {
                "New Tab".to_string()
            }
        }
    }

    /// One open tab: its page view, the page container in the stack, and the
    /// pill in the tab strip.
    struct Tab {
        id: usize,
        webview: Rc<wry::WebView>,
        container: gtk::Box,
        pill: gtk::Box,
        info: Arc<Mutex<TabInfo>>,
        /// The inner WebKit widget, for favicons and the inspector.
        kit: ViewSlot,
    }

    /// The inner `WebKitWebView` for a tab, filled in once the view is built.
    ///
    /// Page callbacks can fire before `build_gtk` returns, and the favicon
    /// database lives on the WebKit widget, so the handler parks it here and
    /// the next load event picks it up.
    type ViewSlot = Rc<RefCell<Option<webkit2gtk::WebView>>>;

    /// The tab bar.
    ///
    /// This is deliberately a plain `Box` of pills plus a `Stack`, not a
    /// `Notebook`: a notebook fires `switch-page` / `remove-page` signals from
    /// inside `append_page` and `remove_page`, which would re-enter the
    /// `RefCell` that owns the tab list. Here every mutation is explicit and
    /// nothing borrows the list while a signal is in flight.
    struct Tabs {
        strip: gtk::Box,
        stack: gtk::Stack,
        open: Vec<Tab>,
        active: Option<usize>,
        next_id: usize,
        /// URLs of recently closed tabs, newest last, for "Reopen Closed Tab".
        closed: Vec<String>,
    }

    impl Tabs {
        fn find(&self, id: usize) -> Option<&Tab> {
            self.open.iter().find(|tab| tab.id == id)
        }

        fn index_of(&self, id: usize) -> Option<usize> {
            self.open.iter().position(|tab| tab.id == id)
        }

        fn active_tab(&self) -> Option<&Tab> {
            self.active.and_then(|id| self.find(id))
        }
    }

    /// The pieces of chrome that follow the active tab.
    #[derive(Clone)]
    struct Chrome {
        url_entry: gtk::Entry,
        star: gtk::ToggleButton,
        /// Shield button: the ad blocker toggle for the current site.
        shield: gtk::ToggleButton,
        window: gtk::Window,
    }

    /// Build the browser window and run the GTK main loop.
    pub fn run(shared: Arc<Shared>, start_url: String) -> Result<(), String> {
        gtk::init().map_err(|e| format!("Could not start GTK: {e}"))?;

        // The chrome stylesheet must go on before any widget is built.
        apply_chrome_theme();

        // Compile the ad-block ruleset once, before any page view exists.
        adblock::compile();
        log::info!("ad blocker ready: {}", adblock::is_ready());

        // Menu handlers need the tabs and chrome that are built after the menu
        // bar, so they are installed into this slot once everything exists.
        type ActionSlot = Rc<RefCell<Option<Box<dyn Fn(menu::Action)>>>>;

        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_title("Quakon");
        window.set_default_size(1280, 840);
        set_window_icon(&window);

        // --- tab strip -------------------------------------------------
        let strip = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        strip.style_context().add_class("tabstrip");

        let strip_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .build();
        strip_scroll.style_context().add_class("tabscroll");
        strip_scroll.add(&strip);

        let new_tab = tool_button("+");
        new_tab.style_context().add_class("newtab");
        new_tab.set_tooltip_text(Some("New tab (Ctrl+T)"));

        // --- menu bar (File, Edit, View, Go, Tabs, Bookmarks, Tools) -----
        //
        // Actions can't be wired yet — they need `tabs`, `shared` and the
        // chrome, which are built below — so the handler is installed through
        // a slot that is filled in before the main loop starts.
        let actions: ActionSlot = Rc::new(RefCell::new(None));
        let actions_slot = Rc::clone(&actions);
        let menubar = menu::build_menu_bar(move |action| {
            if let Some(handler) = actions_slot.borrow().as_ref() {
                handler(action);
            }
        });
        let actions_slot = Rc::clone(&actions);
        let (menu_button, menu_popover) = menu::build_menu_button(move |action| {
            if let Some(handler) = actions_slot.borrow().as_ref() {
                handler(action);
            }
        });
        let _ = menu_popover;

        // --- toolbar ---------------------------------------------------
        let back = tool_button("←");
        back.set_tooltip_text(Some("Back"));
        let forward = tool_button("→");
        forward.set_tooltip_text(Some("Forward"));
        let reload = tool_button("⟳");
        reload.set_tooltip_text(Some("Reload (Ctrl+R)"));
        let home = tool_button("⌂");
        home.set_tooltip_text(Some("Home"));

        let star = gtk::ToggleButton::with_label("☆");
        star.set_relief(gtk::ReliefStyle::None);
        star.style_context().add_class("tool");
        star.set_tooltip_text(Some("Bookmark this page"));

        // The ad blocker lives at the head of the address bar, as in Brave:
        // a shield that is filled when blocking is on for this site.
        let shield = gtk::ToggleButton::with_label("⛉");
        shield.set_relief(gtk::ReliefStyle::None);
        shield.style_context().add_class("tool");
        shield.style_context().add_class("shield");
        shield.set_active(true);
        shield.set_tooltip_text(Some("Ad blocker is on for this site"));

        let url_entry = gtk::Entry::builder()
            .placeholder_text("Search or enter address")
            .hexpand(true)
            .build();
        url_entry.style_context().add_class("url");

        let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        toolbar.style_context().add_class("toolbar");
        for widget in [&back, &forward, &reload] {
            toolbar.pack_start(widget, false, false, 0);
        }
        toolbar.pack_start(&shield, false, false, 0);
        toolbar.pack_start(&url_entry, true, true, 0);
        toolbar.pack_start(&star, false, false, 0);
        toolbar.pack_start(&home, false, false, 0);
        toolbar.pack_start(&menu_button, false, false, 0);

        // --- page area -------------------------------------------------
        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::None);
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // Tabs get their own full-width row. Inside the header bar's custom
        // title they were clipped to whatever space the title slot had, which
        // made the tab bar unusable.
        let tabrow = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        tabrow.style_context().add_class("tabrow");
        tabrow.pack_start(&strip_scroll, true, true, 0);
        tabrow.pack_start(&new_tab, false, false, 0);

        root.pack_start(&tabrow, false, false, 0);
        root.pack_start(&toolbar, false, false, 0);
        root.pack_start(&stack, true, true, 0);
        window.add(&root);
        // The title bar keeps the brand, the menus and the window buttons.
        install_header(&window, &menubar);
        // One WebContext for every tab: shared cookies and sessions.
        let web_context = Rc::new(RefCell::new(wry::WebContext::new(None)));
        let tabs = Rc::new(RefCell::new(Tabs {
            strip: strip.clone(),
            stack: stack.clone(),
            open: Vec::new(),
            active: None,
            next_id: 0,
            closed: Vec::new(),
        }));

        let chrome = Chrome {
            url_entry: url_entry.clone(),
            star: star.clone(),
            shield: shield.clone(),
            window: window.clone(),
        };

        create_tab(&tabs, &shared, &web_context, &start_url, &chrome)?;

        // --- toolbar wiring --------------------------------------------
        {
            let tabs = Rc::clone(&tabs);
            back.connect_clicked(move |_| {
                if let Some(tab) = tabs.borrow().active_tab() {
                    let _ = tab.webview.go_back();
                }
            });
        }
        {
            let tabs = Rc::clone(&tabs);
            forward.connect_clicked(move |_| {
                if let Some(tab) = tabs.borrow().active_tab() {
                    let _ = tab.webview.go_forward();
                }
            });
        }
        {
            let tabs = Rc::clone(&tabs);
            reload.connect_clicked(move |_| {
                if let Some(tab) = tabs.borrow().active_tab() {
                    let _ = tab.webview.reload();
                }
            });
        }
        {
            let tabs = Rc::clone(&tabs);
            let shared = Arc::clone(&shared);
            home.connect_clicked(move |_| {
                let target = shared.lock_store().settings.homepage.clone();
                if let Some(tab) = tabs.borrow().active_tab() {
                    let _ = tab.webview.load_url(&target);
                }
            });
        }
        {
            let tabs = Rc::clone(&tabs);
            let shared = Arc::clone(&shared);
            url_entry.connect_activate(move |entry| {
                let raw = entry.text().to_string();
                let engine = shared.lock_store().settings.search_engine;
                let target = state::resolve_input(&raw, engine);
                if let Some(tab) = tabs.borrow().active_tab() {
                    let _ = tab.webview.load_url(&target);
                }
            });
        }
        {
            let tabs = Rc::clone(&tabs);
            let shared = Arc::clone(&shared);
            star.connect_toggled(move |star| {
                let (url, title) = {
                    let tabs = tabs.borrow();
                    match tabs.active_tab() {
                        Some(tab) => (
                            tab.webview.url().unwrap_or_default(),
                            tab.info.lock().unwrap().title.clone(),
                        ),
                        None => return,
                    }
                };
                if url.is_empty() || url.starts_with("quakon://") {
                    return;
                }
                let title = if title.trim().is_empty() {
                    url.clone()
                } else {
                    title
                };
                let bookmarked = shared.lock_store().toggle_bookmark(&url, &title);
                shared.save();
                star.set_label(if bookmarked { "★" } else { "☆" });
            });
        }
        {
            // The shield toggles blocking for the current site, then reloads so
            // the change takes effect immediately. WebKit can only add or
            // remove filters between loads, so a reload is the honest way to
            // apply the new state.
            let tabs = Rc::clone(&tabs);
            let shared = Arc::clone(&shared);
            let shield_for_handler = shield.clone();
            shield.connect_toggled(move |_| {
                let url = {
                    let tabs = tabs.borrow();
                    match tabs.active_tab() {
                        Some(tab) => tab
                            .webview
                            .url()
                            .unwrap_or_else(|_| tab.info.lock().unwrap().url.clone()),
                        None => return,
                    }
                };
                let Some(host) = state::site_host(&url) else {
                    return;
                };
                let on = shield_for_handler.is_active();
                shared.set_adblock(&host, on);
                let tabs = tabs.borrow();
                if let Some(tab) = tabs.active_tab() {
                    if let Some(view) = tab.kit.borrow().as_ref() {
                        if let Some(manager) = view.user_content_manager() {
                            if on {
                                adblock::apply(&manager);
                            } else {
                                adblock::suspend(&manager);
                            }
                        }
                    }
                    let _ = tab.webview.reload();
                }
            });
        }
        {
            let tabs = Rc::clone(&tabs);
            let shared = Arc::clone(&shared);
            let web_context = Rc::clone(&web_context);
            let chrome = chrome.clone();
            new_tab.connect_clicked(move |_| {
                let target = shared.new_tab_url();
                let _ = create_tab(&tabs, &shared, &web_context, &target, &chrome);
            });
        }
        // --- one action handler for menu bar, menu button and shortcuts ----
        //
        // Everything the chrome can do lives here, so the menu, the three-dot
        // button and the keyboard cannot drift apart.
        {
            let tabs = Rc::clone(&tabs);
            let shared = Arc::clone(&shared);
            let web_context = Rc::clone(&web_context);
            let chrome = chrome.clone();

            let handler = move |action: menu::Action| {
                perform(&action, &tabs, &shared, &web_context, &chrome);
            };
            *actions.borrow_mut() = Some(Box::new(handler));
        }
        {
            // Ctrl+T/W/L/R/D, Ctrl+Shift+T, Ctrl+Q, Ctrl+±/0, F11, F12, Alt+←/→.
            let tabs = Rc::clone(&tabs);
            let shared = Arc::clone(&shared);
            let web_context = Rc::clone(&web_context);
            let chrome = chrome.clone();
            window.connect_key_press_event(move |_, event| {
                use gtk::gdk::keys::constants as key;

                let ctrl = event
                    .state()
                    .contains(gtk::gdk::ModifierType::CONTROL_MASK);
                let shift = event.state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
                let alt = event.state().contains(gtk::gdk::ModifierType::MOD1_MASK);

                let action = match event.keyval() {
                    key::t if ctrl && shift => Some(menu::Action::ReopenTab),
                    key::t if ctrl => Some(menu::Action::NewTab),
                    key::w if ctrl => Some(menu::Action::CloseTab),
                    key::l if ctrl => Some(menu::Action::FocusAddress),
                    key::r if ctrl => Some(menu::Action::Reload),
                    key::d if ctrl => Some(menu::Action::ToggleBookmark),
                    key::h if ctrl => Some(menu::Action::History),
                    key::j if ctrl => Some(menu::Action::Downloads),
                    key::q if ctrl => Some(menu::Action::Quit),
                    key::comma if ctrl => Some(menu::Action::Settings),
                    key::plus | key::equal if ctrl => Some(menu::Action::ZoomIn),
                    key::minus if ctrl => Some(menu::Action::ZoomOut),
                    key::_0 if ctrl => Some(menu::Action::ZoomReset),
                    key::Left if alt => Some(menu::Action::Back),
                    key::Right if alt => Some(menu::Action::Forward),
                    key::F11 => Some(menu::Action::FullScreen),
                    key::F12 => Some(menu::Action::DevTools),
                    _ => None,
                };

                match action {
                    Some(action) => {
                        perform(&action, &tabs, &shared, &web_context, &chrome);
                        gtk::glib::Propagation::Stop
                    }
                    None => gtk::glib::Propagation::Proceed,
                }
            });
        }
        {
            // The chrome is dark, so tell GTK and the pages to say so. This
            // also makes GTK's own scrollbars and dialogs come out dark.
            if let Some(settings) = gtk::Settings::default() {
                settings.set_gtk_application_prefer_dark_theme(true);
            }
        }
        // The user's own cursor theme, so Quakon doesn't impose a different
        // pointer on them. GTK uses `XCURSOR_THEME` when nothing is set.
        {
            if let Some(settings) = gtk::Settings::default() {
                if std::env::var_os("XCURSOR_THEME").is_none() {
                    if let Some((name, size)) = desktop_cursor() {
                        settings.set_gtk_cursor_theme_name(Some(&name));
                        if size > 0 {
                            settings.set_gtk_cursor_theme_size(size);
                        }
                    }
                }
            }
        }
        // A small pump for work that arrives from page callbacks.
        {
            let shared = Arc::clone(&shared);
            let tabs = Rc::clone(&tabs);
            let chrome = chrome.clone();
            let web_context = Rc::clone(&web_context);

            gtk::glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
                if let Some(url) = shared.take_open_tab() {
                    let _ = create_tab(&tabs, &shared, &web_context, &url, &chrome);
                }
                // A check or download finished: reload every settings tab so
                // the new state shows. The meta refresh only re-fetches on a
                // timer, which needlessly stalls the final result.
                if shared.take_settings_reload() {
                    for tab in &tabs.borrow().open {
                        if is_settings_url(&tab.info) {
                            let _ = tab.webview.reload();
                        }
                    }
                }
                gtk::glib::ControlFlow::Continue
            });
        }

        window.connect_destroy(|_| gtk::main_quit());
        window.show_all();
        sync_tabs(&shared, &tabs, &chrome);

        gtk::main();
        Ok(())
    }

    // Page zoom for this session, and whether the window is fullscreen.
    //
    // Both are view settings rather than stored preferences, so they live here
    // instead of in the saved store. The window has no `is_fullscreen` in GTK3.
    thread_local! {
        static ZOOM: std::cell::Cell<f64> = const { std::cell::Cell::new(1.0) };
        static FULLSCREEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Carry out one [`menu::Action`].
    ///
    /// Every UI entry point (menu bar, three-dot menu, keyboard) ends up here,
    /// so all three behave identically.
    fn perform(
        action: &menu::Action,
        tabs: &Rc<RefCell<Tabs>>,
        shared: &Arc<Shared>,
        web_context: &Rc<RefCell<wry::WebContext>>,
        chrome: &Chrome,
    ) {
        use menu::Action;

        // A few actions work on "the active tab"; read it once here.
        let active = || -> Option<usize> { tabs.borrow().active };

        match action {
            Action::NewTab => {
                let target = shared.new_tab_url();
                let _ = create_tab(tabs, shared, web_context, &target, chrome);
            }
            Action::CloseTab => {
                if let Some(id) = active() {
                    close_tab(tabs, shared, web_context, id, chrome);
                }
            }
            Action::ReopenTab => {
                let url = tabs.borrow_mut().closed.pop();
                if let Some(url) = url {
                    let _ = create_tab(tabs, shared, web_context, &url, chrome);
                }
            }
            Action::Quit => {
                shared.save();
                gtk::main_quit();
            }
            Action::Settings | Action::History | Action::Bookmarks | Action::Downloads
            | Action::About => {
                let route = match action {
                    Action::Settings => state::INTERNAL_SETTINGS,
                    Action::History => state::INTERNAL_HISTORY,
                    Action::Bookmarks => state::INTERNAL_BOOKMARKS,
                    Action::Downloads => state::INTERNAL_DOWNLOADS,
                    _ => state::INTERNAL_ABOUT,
                };
                load_in_tab(tabs, shared, web_context, chrome, route);
            }
            Action::Home => {
                let target = shared.lock_store().settings.homepage.clone();
                load_in_tab(tabs, shared, web_context, chrome, &target);
            }
            Action::Back => with_active(tabs, |tab| {
                let _ = tab.webview.go_back();
            }),
            Action::Forward => with_active(tabs, |tab| {
                let _ = tab.webview.go_forward();
            }),
            Action::Reload => with_active(tabs, |tab| {
                let _ = tab.webview.reload();
            }),
            Action::FocusAddress => {
                chrome.url_entry.grab_focus();
                chrome.url_entry.select_region(0, -1);
            }
            Action::ToggleBookmark => {
                let (url, title) = match tabs.borrow().active_tab() {
                    Some(tab) => (
                        tab.webview.url().unwrap_or_default(),
                        tab.info.lock().unwrap().title.clone(),
                    ),
                    None => return,
                };
                if url.is_empty() || url.starts_with("quakon://") {
                    return;
                }
                let title = if title.trim().is_empty() {
                    url.clone()
                } else {
                    title
                };
                let bookmarked = shared.lock_store().toggle_bookmark(&url, &title);
                shared.save();
                chrome
                    .star
                    .set_label(if bookmarked { "★" } else { "☆" });
            }
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => {
                let next = ZOOM.with(|zoom| {
                    let value = match action {
                        Action::ZoomIn => (zoom.get() * 1.1).min(3.0),
                        Action::ZoomOut => (zoom.get() / 1.1).max(0.4),
                        _ => 1.0,
                    };
                    zoom.set(value);
                    value
                });
                with_active(tabs, |tab| {
                    let _ = tab.webview.zoom(next);
                });
            }
            Action::FullScreen => {
            let fullscreen = !FULLSCREEN.with(|flag| {
                let now = !flag.get();
                flag.set(now);
                now
            });
            if fullscreen {
                chrome.window.fullscreen();
            } else {
                chrome.window.unfullscreen();
            }
            }
            Action::DevTools => {
                let kit = tabs
                    .borrow()
                    .active_tab()
                    .and_then(|tab| tab.kit.borrow().clone());
                if let Some(view) = kit {
                    if let Some(inspector) = view.inspector() {
                        // `show` opens the inspector in its own window on
                        // WebKitGTK, which is what a DevTools action should do.
                        webkit2gtk::WebInspectorExt::show(&inspector);
                    }
                }
            }
        }
    }

    /// Run `f` with the active tab, if there is one.
    fn with_active<F>(tabs: &Rc<RefCell<Tabs>>, f: F)
    where
        F: FnOnce(&Tab),
    {
        if let Some(tab) = tabs.borrow().active_tab() {
            f(tab);
        }
    }

    /// Load `url` in the active tab.
    fn load_in_tab(
        tabs: &Rc<RefCell<Tabs>>,
        shared: &Arc<Shared>,
        web_context: &Rc<RefCell<wry::WebContext>>,
        chrome: &Chrome,
        url: &str,
    ) {
        // Internal pages open in the current tab — the expected behaviour for
        // Settings, History and the rest. If there is no tab at all, make one.
        let has_tab = !tabs.borrow().open.is_empty();
        if has_tab {
            with_active(tabs, |tab| {
                let _ = tab.webview.load_url(url);
            });
        } else {
            let _ = create_tab(tabs, shared, web_context, url, chrome);
        }
    }

    /// The desktop's cursor theme and size, if it has set them.
    fn desktop_cursor() -> Option<(String, i32)> {
        #[cfg(target_os = "linux")]
        {
            let name = gsettings_string("org.gnome.desktop.interface", "cursor-theme")?;
            if name.is_empty() {
                return None;
            }
            let size = gsettings_int("org.gnome.desktop.interface", "cursor-size").unwrap_or(0);
            return Some((name, size));
        }
        #[allow(unreachable_code)]
        None
    }

    /// Read a string key from a GSettings schema, if the schema exists.
    #[cfg(target_os = "linux")]
    fn gsettings_string(schema: &str, key: &str) -> Option<String> {
        use gtk::gio::prelude::*;

        let source = gtk::gio::SettingsSchemaSource::default()?;
        source.lookup(schema, true)?;
        let settings = gtk::gio::Settings::new(schema);
        Some(settings.string(key).to_string())
    }

    /// Read an integer key from a GSettings schema, if the schema exists.
    #[cfg(target_os = "linux")]
    fn gsettings_int(schema: &str, key: &str) -> Option<i32> {
        use gtk::gio::prelude::*;

        let source = gtk::gio::SettingsSchemaSource::default()?;
        source.lookup(schema, true)?;
        let settings = gtk::gio::Settings::new(schema);
        Some(settings.int(key))
    }

    /// Build the title bar: brand and menus on the left, window buttons right.
    ///
    /// The tabs are deliberately *not* in here — they need the full window
    /// width, so they get their own row directly below.
    fn install_header(window: &gtk::Window, menubar: &gtk::MenuBar) {
        let header = gtk::HeaderBar::new();
        header.style_context().add_class("headerbar");
        header.set_show_close_button(true);
        header.set_title(Some(""));

        let lead = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        lead.style_context().add_class("header-lead");
        lead.pack_start(&brand_image(), false, false, 0);
        lead.pack_start(menubar, false, false, 0);

        header.pack_start(&lead);
        window.set_titlebar(Some(&header));
        header.show_all();
    }

    fn tool_button(label: &str) -> gtk::Button {
        let button = gtk::Button::with_label(label);
        button.set_relief(gtk::ReliefStyle::None);
        button.style_context().add_class("tool");
        button
    }

    fn brand_image() -> gtk::Image {
        let bytes = include_bytes!("../assets/icons/quakon-64.png");
        let stream = gtk::gio::MemoryInputStream::from_bytes(&gtk::glib::Bytes::from_static(bytes));
        match gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, None::<&gtk::gio::Cancellable>) {
            Ok(pixbuf) => {
                // Scale explicitly: `set_pixel_size` is ignored for images built
                // from a pixbuf, which left the logo rendering at 64 px.
                let scaled = pixbuf.scale_simple(20, 20, gtk::gdk_pixbuf::InterpType::Bilinear);
                let image = match scaled {
                    Some(scaled) => gtk::Image::from_pixbuf(Some(&scaled)),
                    None => gtk::Image::from_pixbuf(Some(&pixbuf)),
                };
                image.style_context().add_class("brand");
                image
            }
            Err(_) => gtk::Image::from_icon_name(Some("web-browser"), gtk::IconSize::Menu),
        }
    }

    /// Open a new tab, show it, and return its id.
    fn create_tab(
        tabs: &Rc<RefCell<Tabs>>,
        shared: &Arc<Shared>,
        web_context: &Rc<RefCell<wry::WebContext>>,
        url: &str,
        chrome: &Chrome,
    ) -> Result<usize, String> {
        let id = {
            let mut tabs = tabs.borrow_mut();
            let id = tabs.next_id;
            tabs.next_id += 1;
            id
        };
        let web_context = Rc::clone(web_context);

        let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let info = Arc::new(Mutex::new(TabInfo::default()));

        let label = gtk::Label::new(Some("New Tab"));
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_max_width_chars(18);
        label.set_width_chars(9);
        label.style_context().add_class("tab-label");

        let badge = Badge::new();
        badge.show_letter("New Tab");

        let webview = build_webview(
            shared,
            &web_context,
            tabs,
            url,
            id,
            &info,
            &label,
            &badge,
            &container,
            chrome,
        )?;
        let (webview, kit) = webview;
        let webview = Rc::new(webview);

        // The card: [favicon] [title ......] [×], all on one rounded surface.
        let pill = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        pill.style_context().add_class("tab");

        let title = gtk::Button::new();
        title.set_relief(gtk::ReliefStyle::None);
        title.style_context().add_class("tab-title");
        title.set_tooltip_text(Some(url));

        let text = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        text.pack_start(badge.widget(), false, false, 0);
        text.pack_start(&label, true, true, 0);
        title.add(&text);

        let close = gtk::Button::with_label("×");
        close.set_relief(gtk::ReliefStyle::None);
        close.style_context().add_class("tab-close");
        close.set_tooltip_text(Some("Close tab (Ctrl+W)"));

        pill.pack_start(&title, true, true, 0);
        pill.pack_start(&close, false, false, 0);

        let name = format!("tab-{id}");
        {
            let mut tabs = tabs.borrow_mut();
            tabs.stack.add_named(&container, &name);
            tabs.strip.pack_start(&pill, false, false, 0);
            tabs.open.push(Tab {
                id,
                webview,
                container: container.clone(),
                pill: pill.clone(),
                info,
                kit,
            });
        }
        container.show_all();
        pill.show_all();

        {
            let tabs = Rc::clone(tabs);
            let shared = Arc::clone(shared);
            let chrome = chrome.clone();
            title.connect_clicked(move |_| activate(&tabs, &shared, id, &chrome));
        }
        {
            let tabs = Rc::clone(tabs);
            let shared = Arc::clone(shared);
            let chrome = chrome.clone();
            let web_context = Rc::clone(&web_context);
            close.connect_clicked(move |_| {
                close_tab(&tabs, &shared, &web_context, id, &chrome);
            });
        }

        activate(tabs, shared, id, chrome);
        Ok(id)
    }

    /// Show tab `id` and bring the toolbar and window title in step.
    fn activate(tabs: &Rc<RefCell<Tabs>>, shared: &Arc<Shared>, id: usize, chrome: &Chrome) {
        {
            let mut tabs = tabs.borrow_mut();
            if tabs.find(id).is_none() {
                return;
            }
            tabs.active = Some(id);
            tabs.stack.set_visible_child_name(&format!("tab-{id}"));

            for tab in &tabs.open {
                let style = tab.pill.style_context();
                if tab.id == id {
                    style.add_class("active");
                } else {
                    style.remove_class("active");
                }
            }
        }
        sync_tabs(shared, tabs, chrome);
    }

    /// Close tab `id`, choosing a neighbour — or a fresh tab — to show next.
    fn close_tab(
        tabs: &Rc<RefCell<Tabs>>,
        shared: &Arc<Shared>,
        web_context: &Rc<RefCell<wry::WebContext>>,
        id: usize,
        chrome: &Chrome,
    ) {
        let (index, was_active, now_empty) = {
            let mut tabs = tabs.borrow_mut();
            let Some(index) = tabs.index_of(id) else { return };
            let was_active = tabs.active == Some(id);

            let tab = tabs.open.remove(index);
            let url = tab.webview.url().unwrap_or_default();
            tabs.strip.remove(&tab.pill);
            tabs.stack.remove(&tab.container);
            if was_active {
                tabs.active = None;
            }
            // Remember the tab so Ctrl+Shift+T can bring it back.
            if !url.is_empty() && url != "about:blank" {
                tabs.closed.push(url);
                if tabs.closed.len() > 25 {
                    tabs.closed.remove(0);
                }
            }

            (index, was_active, tabs.open.is_empty())
        };

        if now_empty {
            let target = shared.new_tab_url();
            let _ = create_tab(tabs, shared, web_context, &target, chrome);
            return;
        }

        if was_active {
            let next = {
                let tabs = tabs.borrow();
                tabs.open[index.min(tabs.open.len() - 1)].id
            };
            activate(tabs, shared, next, chrome);
        } else {
            sync_tabs(shared, tabs, chrome);
        }
    }

    /// Build one tab's page view.
    ///
    /// The engine reports the title and URL asynchronously, so the handlers
    /// update the shared `TabInfo`, the tab label, and — when this tab is the
    /// visible one — the toolbar and window title.
    #[allow(clippy::too_many_arguments)]
    fn build_webview(
        shared: &Arc<Shared>,
        web_context: &Rc<RefCell<wry::WebContext>>,
        tabs: &Rc<RefCell<Tabs>>,
        url: &str,
        id: usize,
        info: &Arc<Mutex<TabInfo>>,
        label: &gtk::Label,
        badge: &Badge,
        container: &gtk::Box,
        chrome: &Chrome,
    ) -> Result<(wry::WebView, ViewSlot), String> {
        let shared_proto = Arc::clone(shared);
        let shared_title = Arc::clone(shared);
        let shared_load = Arc::clone(shared);
        let shared_download = Arc::clone(shared);
        let shared_open = Arc::clone(shared);

        let title_info = Arc::clone(info);
        let title_url_info = Arc::clone(info);
        let load_info = Arc::clone(info);

        let title_label = label.clone();
        let load_label = label.clone();
        let title_badge = badge.clone();
        let load_badge = badge.clone();
        let title_tabs = Rc::clone(tabs);
        let load_tabs = Rc::clone(tabs);
        let title_chrome = chrome.clone();
        let load_chrome = chrome.clone();

        // Filled in by `create_tab` right after the view is built.
        let view_slot: ViewSlot = Rc::new(RefCell::new(None));
        let load_view_slot = Rc::clone(&view_slot);

        let context = &mut *web_context.borrow_mut();

        // `quakon://` may only be registered once per context, and wry treats
        // a second attempt as a build error. That is what made opening a
        // second tab fail. Register it only if this context doesn't have it.
        let needs_protocol = !context.is_custom_protocol_registered("quakon");

        let mut builder = wry::WebViewBuilder::new_with_web_context(context)
            .with_user_agent(state::USER_AGENT)
            .with_url(url)
            .with_devtools(true);

        if needs_protocol {
            builder = builder.with_custom_protocol("quakon".into(), move |_req_id, request| {
                let html = internal_response(&request.uri().to_string(), &shared_proto);
                wry::http::Response::builder()
                    .header("Content-Type", "text/html; charset=utf-8")
                    .body(std::borrow::Cow::<'static, [u8]>::Owned(html.into_bytes()))
                    .unwrap_or_else(|_| {
                        wry::http::Response::new(std::borrow::Cow::Borrowed(&[][..]))
                    })
            });
        }

        let builder = builder
            .with_document_title_changed_handler(move |title| {
                title_info.lock().unwrap().title = title.clone();
                shared_title.retitle(&load_url(&title_url_info), &title);
                title_label.set_text(&title);
                title_badge.show_letter(&title);
                if is_active(&title_tabs, id) {
                    title_chrome.window.set_title(&format!("{title} — Quakon"));
                }
            })
            .with_on_page_load_handler(move |event, url| {
                let mut info = load_info.lock().unwrap();
                match event {
                    PageLoadEvent::Started => {
                        info.url = url;
                        info.title.clear();
                        let strip = info.strip_label();
                        drop(info);
                        load_label.set_text(&strip);
                        load_badge.show_letter(&strip);
                        if is_active(&load_tabs, id) {
                            sync_tabs(&shared_load, &load_tabs, &load_chrome);
                        }
                    }
                    PageLoadEvent::Finished => {
                        info.url = url.clone();
                        let title = info.title.clone();
                        let strip = info.strip_label();
                        drop(info);
                        load_label.set_text(&strip);
                        shared_load.record_visit(&url, &title);
                        // Now that the page has loaded, ask the engine for the
                        // site's favicon; the letter stays until it arrives.
                        if let Some(view) = load_view_slot.borrow().as_ref() {
                            load_badge.load(view, &url, &strip);
                        } else {
                            load_badge.show_letter(&strip);
                        }
                        if is_active(&load_tabs, id) {
                            sync_tabs(&shared_load, &load_tabs, &load_chrome);
                        }
                    }
                }
            })
            .with_new_window_req_handler(move |url, _features| {
                // window.open() and target=_blank open a Quakon tab.
                shared_open.request_open_tab(url);
                wry::NewWindowResponse::Deny
            })
            .with_download_completed_handler(move |url, path, ok| {
                note_download(&shared_download, url, path, ok);
            });

        let webview = builder
            .build_gtk(container)
            .map_err(|e| format!("Could not create the page view: {e}"))?;

        // Hand the inner WebKit widget to the handlers that need it.
        if let Some(view) = find_webkit_view(container.upcast_ref()) {
            install_dark_page_style(&view);
            install_adblock(&view, shared, url);
            *view_slot.borrow_mut() = Some(view);
        }

        Ok((webview, Rc::clone(&view_slot)))
    }

    /// Make web pages dark.
    ///
    /// WebKitGTK derives `prefers-color-scheme` from GTK's dark-theme flag
    /// (set at startup), so sites with a dark theme of their own get it. The
    /// user stylesheet then recolours any page that ignores that.
    fn install_dark_page_style(view: &webkit2gtk::WebView) {
        use webkit2gtk::{
            UserContentInjectedFrames, UserContentManagerExt, UserStyleLevel, UserStyleSheet,
        };

        let Some(manager) = view.user_content_manager() else {
            return;
        };
        let sheet = UserStyleSheet::new(
            state::DARK_PAGE_CSS,
            UserContentInjectedFrames::AllFrames,
            UserStyleLevel::User,
            &["*"],
            &[],
        );
        manager.add_style_sheet(&sheet);
    }

    /// Attach the ad-block ruleset to a page view, unless the user has turned
    /// it off for the site this tab starts on.
    fn install_adblock(view: &webkit2gtk::WebView, shared: &Arc<Shared>, url: &str) {
        let Some(manager) = view.user_content_manager() else {
            return;
        };
        // A URL with no host is not blockable, so leave the ruleset on.
        let enabled = state::site_host(url).map_or(true, |host| shared.adblock_on(&host));
        if enabled {
            adblock::apply(&manager);
        }
    }

    /// Is tab `id` the one currently shown?
    fn is_active(tabs: &Rc<RefCell<Tabs>>, id: usize) -> bool {
        tabs.borrow().active == Some(id)
    }

    fn load_url(info: &Arc<Mutex<TabInfo>>) -> String {
        info.lock().unwrap().url.clone()
    }

    /// Is this tab showing the settings page?
    ///
    /// Matched on the canonical route rather than the raw URL: the tab may
    /// hold `quakon://settings?clear=1` or a trailing slash.
    fn is_settings_url(info: &Arc<Mutex<TabInfo>>) -> bool {
        pages::canonical_route(&load_url(info)).eq_ignore_ascii_case(state::INTERNAL_SETTINGS)
    }

    /// One-letter badge for a tab, taken from its label.
    fn tab_initial(label: &str) -> String {
        let trimmed = label.trim();
        let ch = trimmed
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('•');
        ch.to_uppercase().to_string()
    }

    /// Push the active tab's URL, bookmark state and title into the chrome.
    fn sync_tabs(shared: &Arc<Shared>, tabs: &Rc<RefCell<Tabs>>, chrome: &Chrome) {
        shared.set_tab_count(tabs.borrow().open.len());

        let (url, title) = {
            let tabs = tabs.borrow();
            match tabs.active_tab() {
                Some(tab) => {
                    let url = tab
                        .webview
                        .url()
                        .unwrap_or_else(|_| tab.info.lock().unwrap().url.clone());
                    let title = tab.info.lock().unwrap().title.clone();
                    (url, title)
                }
                None => (String::new(), String::new()),
            }
        };

        chrome.url_entry.set_text(&url);
        chrome
            .star
            .set_label(if shared.is_bookmarked(&url) { "★" } else { "☆" });

        // The shield mirrors the ad-blocker state for this site. Internal pages
        // and blank tabs have no site to block, so the button quietly waits.
        // If WebKit refused the ruleset, the control is disabled rather than
        // claiming protection that isn't there.
        let ready = adblock::is_ready();
        let shield_on = match state::site_host(&url) {
            Some(host) => shared.adblock_on(&host),
            None => true,
        };
        chrome.shield.set_sensitive(ready && state::site_host(&url).is_some());
        chrome.shield.set_active(shield_on);
        chrome.shield.set_tooltip_text(Some(match (ready, shield_on) {
            (false, _) => "Ad blocker rules could not be loaded",
            (true, true) => "Ad blocker is on for this site",
            (true, false) => "Ad blocker is off for this site",
        }));

        let shown = if title.trim().is_empty() {
            "Quakon".to_string()
        } else {
            format!("{title} — Quakon")
        };
        chrome.window.set_title(&shown);
    }

    fn set_window_icon(window: &gtk::Window) {
        let bytes = include_bytes!("../assets/icons/quakon-128.png");
        let stream = gtk::gio::MemoryInputStream::from_bytes(&gtk::glib::Bytes::from_static(bytes));
        if let Ok(pixbuf) =
            gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, None::<&gtk::gio::Cancellable>)
        {
            window.set_icon(Some(&pixbuf));
        }
    }

    /// Install Quakon's dark chrome stylesheet.
    ///
    /// Called once at startup. The chrome is dark-only, so there is no
    /// provider to swap out later.
    fn apply_chrome_theme() {
        let Some(screen) = gtk::gdk::Screen::default() else {
            return;
        };
        let provider = gtk::CssProvider::new();
        if provider.load_from_data(DARK_CSS.as_bytes()).is_ok() {
            gtk::StyleContext::add_provider_for_screen(
                &screen,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    }

    const DARK_CSS: &str = r#"
window { background: #0b0e13; }
.tabscroll, .tabscroll viewport { background: transparent; }
.tabscroll scrollbar { min-width: 0; min-height: 0; opacity: 0; }
.tabstrip { padding: 0; }

/* Tab cards, Brave-style: inactive tabs are quiet, the active one is a filled
   rounded card that reads as part of the toolbar. */
.tab {
  background: transparent;
  border: none;
  border-radius: 8px;
  margin: 0 2px;
  min-height: 32px;
  min-width: 120px;
}
.tab:hover { background: #1c2330; }
.tab.active { background: #2a3140; }
.tab.active:hover { background: #303848; }

.badge { min-width: 16px; min-height: 16px; margin-left: 8px; }
.badge-letter {
  font-size: 9px; font-weight: 700; color: #a9b8cd;
  background: #2a3444; border-radius: 4px; padding: 1px 4px;
}
.tab.active .badge-letter { background: #f2c14e; color: #1a1405; }

.tab-title {
  background: transparent; border: none; box-shadow: none;
  padding: 5px 4px; border-radius: 8px;
  color: #97a4b7; font-size: 12.5px;
}
.tab.active .tab-title { color: #f0f3f8; }
.tab-title:hover { color: #ffffff; }

.tab-close {
  background: transparent; border: none; box-shadow: none;
  color: #7b8798; padding: 0 6px; min-height: 16px; min-width: 16px;
  font-size: 15px; border-radius: 6px; margin-right: 6px;
}
.tab-close:hover { background: #3a4356; color: #ffffff; }

.newtab { color: #9aa7ba; font-size: 18px; font-weight: 500;
          padding: 2px 8px; border-radius: 8px; min-height: 26px; }
.newtab:hover { background: #1c2330; color: #ffffff; }

.toolbar { background: #0d1117; padding: 4px 10px 8px; }
.tool { color: #c3ccd9; background: transparent; border: none; box-shadow: none;
        padding: 4px 10px; border-radius: 8px; font-size: 15px; min-height: 24px; }
.tool:hover { background: #1c2330; color: #ffffff; }
.tool:checked { color: #f2c14e; }

/* Ad-blocker shield: green when blocking this site, grey when off. */
.tool.shield { font-size: 14px; padding: 4px 8px; }
.tool.shield:checked { color: #4ec98a; }
.tool.shield:disabled { opacity: 0.35; }

entry.url {
  background: #181e28; color: #eaeef5;
  border: 1px solid #232c3b; border-radius: 999px;
  padding: 5px 16px; min-height: 26px;
}
entry.url:focus { border-color: #f2c14e; background: #141a23; }

/* Menu bar: a quiet strip of text that lights up on hover. */
.menubar { background: #0d1117; padding: 0 6px; border-bottom: 1px solid #191f29; }
.menubar > .menu-item {
  color: #97a4b7; font-size: 12.5px; padding: 3px 9px;
  border-radius: 6px; margin: 3px 1px;
}
.menubar > .menu-item:hover { background: #1a212c; color: #ffffff; }

.menu-dropdown { background: #141a23; border: 1px solid #232b39; padding: 5px; }
.menu-dropdown > .menu-item { border-radius: 5px; padding: 0; }
.menu-dropdown > .menu-item:hover { background: #232c3b; }
.menu-dropdown .menu-name { color: #d9e1ec; font-size: 12.5px; }
.menu-dropdown .menu-key { color: #6f7d90; font-size: 11.5px; }
.menu-dropdown separator { background: #232b39; margin: 4px 6px; min-height: 1px; }

/* Three-dot menu. */
.menu-dots { font-size: 17px; font-weight: 700; color: #c3ccd9; }
.menu-button:hover .menu-dots { color: #ffffff; }
.menu-popover { background: transparent; }
.menu-popover > contents { background: #141a23; border: 1px solid #232b39; border-radius: 12px; }
.menu-list { min-width: 220px; }
.menu-row { background: transparent; border: none; box-shadow: none; border-radius: 8px; margin: 0 6px; }
.menu-row:hover { background: #232c3b; }
.menu-row label { color: #d9e1ec; font-size: 12.5px; }
.menu-row .menu-key { color: #6f7d90; font-size: 11.5px; }
.menu-divider { background: #232b39; margin: 5px 8px; min-height: 1px; }

/* Header bar: brand and menus, window buttons at the end. */
.headerbar {
  background: #0d1117; border: none; box-shadow: none;
  padding: 4px 8px; min-height: 38px;
}
.headerbar .titlebar { background: transparent; border: none; box-shadow: none; }
.header-lead { padding-right: 6px; }
.headerbar button { color: #97a4b7; background: transparent; border: none; box-shadow: none; }
.headerbar button:hover { background: #1a212c; color: #ffffff; }
.headerbar .header-title { color: #eaeef5; font-size: 12.5px; font-weight: 600; }

/* The tab row sits under the title bar and spans the full width. */
.tabrow { background: #0d1117; padding: 0 8px 4px; }
"#;
}

// ---------------------------------------------------------------------------
// Windows / macOS: tao + wry
// ---------------------------------------------------------------------------

#[cfg(not(target_os = "linux"))]
mod platform {
    //! The tabbed chrome built on tao + wry.
    //!
    //! There is one native window. Inside it, wry child webviews are laid out
    //! by hand: a fixed-height *chrome* webview at the top that draws the menu
    //! bar, tab strip, toolbar and address bar, and one page webview per tab
    //! filling the area below it. Only the active page is visible.
    //!
    //! Engine callbacks never touch the browser state directly. They post a
    //! [`UserEvent`] to the event loop, which performs the work — the same shape
    //! as the GTK build's idle pump, and it keeps callbacks from re-entering
    //! a borrowed tab list.

    use super::*;
    use crate::actions::Action;
    use crate::chrome;
    use serde_json::json;
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;
    use tao::dpi::PhysicalSize;
    use tao::event::{ElementState, Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
    use tao::window::{Fullscreen, Window, WindowBuilder};
    use wry::{PageLoadEvent, WebView, WebViewBuilder};

    /// Work handed from a webview callback or the chrome to the event loop.
    enum UserEvent {
        Action(Action),
        Navigate(String),
        Activate(usize),
        Close(usize),
        Menu(bool),
        FocusPage,
        Ready,
        OpenTab(String),
        Title(usize, String),
        /// An open settings page should re-fetch itself: a check or download
        /// moved the update state on.
        ReloadSettings,
        Load {
            id: usize,
            finished: bool,
            url: String,
        },
    }

    /// One open tab.
    struct Tab {
        id: usize,
        webview: WebView,
        title: String,
        /// The page's address, already normalised through
        /// [`state::logical_url`] so it reads `quakon://settings`, not
        /// `http://quakon.settings`.
        url: String,
    }

    impl Tab {
        /// What the tab strip shows: the page title, else the host while the
        /// page is still loading, else a generic label.
        fn strip_label(&self) -> String {
            if !self.title.trim().is_empty() {
                self.title.clone()
            } else if !self.url.is_empty() && !state::is_internal(&self.url) {
                state::display_host(&self.url)
            } else {
                "New Tab".to_string()
            }
        }
    }

    /// Everything the event loop owns.
    struct App {
        shared: Arc<Shared>,
        window: Rc<Window>,
        chrome: WebView,
        /// Shared so every tab shares cookies and sessions. Kept alive for the
        /// whole run: dropping it would break `quakon://` on macOS.
        context: Rc<RefCell<wry::WebContext>>,
        proxy: EventLoopProxy<UserEvent>,
        tabs: Vec<Tab>,
        active: Option<usize>,
        next_id: usize,
        /// URLs of recently closed tabs, newest last, for "Reopen Closed Tab".
        closed: Vec<String>,
        /// A menu is open: the chrome covers the window and pages are hidden.
        menu_open: bool,
        fullscreen: bool,
        zoom: f64,
        scale: f64,
        size: PhysicalSize<u32>,
        modifiers: tao::keyboard::ModifiersState,
    }

    impl App {
        fn active_tab(&self) -> Option<&Tab> {
            self.active
                .and_then(|id| self.tabs.iter().find(|tab| tab.id == id))
        }

        /// Map a native key press to an action.
        ///
        /// Mirrors the mapping in `chrome.rs`, for the case where the page view
        /// does not have focus. Ctrl on Windows, Cmd on macOS — as everywhere
        /// else in the chrome.
        fn shortcut_for(&self, event: &tao::event::KeyEvent) -> Option<Action> {
            use tao::keyboard::{Key, KeyCode};

            let command = if cfg!(target_os = "macos") {
                self.modifiers.super_key()
            } else {
                self.modifiers.control_key()
            };
            let alt = self.modifiers.alt_key();
            let shift = self.modifiers.shift_key();

            match event.physical_key {
                KeyCode::KeyT if command => {
                    Some(if shift { Action::ReopenTab } else { Action::NewTab })
                }
                KeyCode::KeyW if command => Some(Action::CloseTab),
                KeyCode::KeyL if command => Some(Action::FocusAddress),
                KeyCode::KeyR if command => Some(Action::Reload),
                KeyCode::KeyD if command => Some(Action::ToggleBookmark),
                KeyCode::KeyH if command => Some(Action::History),
                KeyCode::KeyJ if command => Some(Action::Downloads),
                KeyCode::KeyQ if command => Some(Action::Quit),
                KeyCode::Comma if command => Some(Action::Settings),
                KeyCode::Equal | KeyCode::NumpadAdd if command => Some(Action::ZoomIn),
                KeyCode::Minus | KeyCode::NumpadSubtract if command => Some(Action::ZoomOut),
                KeyCode::Digit0 | KeyCode::Numpad0 if command => Some(Action::ZoomReset),
                KeyCode::ArrowLeft if alt => Some(Action::Back),
                KeyCode::ArrowRight if alt => Some(Action::Forward),
                KeyCode::Home if alt => Some(Action::Home),
                KeyCode::F11 => Some(Action::FullScreen),
                KeyCode::F12 => Some(Action::DevTools),
                _ => match event.logical_key {
                    Key::F11 => Some(Action::FullScreen),
                    Key::F12 => Some(Action::DevTools),
                    _ => None,
                },
            }
        }
    }

    /// Build the window, the chrome and the first tab, then run the loop.
    pub fn run(shared: Arc<Shared>, start_url: String) -> Result<(), String> {
        let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
        let proxy = event_loop.create_proxy();

        // The update worker runs off the UI thread; this is how it wakes the
        // loop to reload an open settings page when a check or download lands.
        {
            let wake = proxy.clone();
            shared.set_reload_notifier(move || {
                let _ = wake.send_event(UserEvent::ReloadSettings);
            });
        }

        // macOS only: without the standard Edit menu, ⌘C/⌘V/⌘X/⌘A/⌘Z and ⌘Q
        // never reach the web view at all. Must come after the event loop
        // exists (tao sets up the NSApplication) and before any web view.
        #[cfg(target_os = "macos")]
        crate::mac_menu::install();

        let window = WindowBuilder::new()
            .with_title("Quakon")
            .with_inner_size(tao::dpi::LogicalSize::new(1280.0, 840.0))
            .with_min_inner_size(tao::dpi::LogicalSize::new(560.0, 360.0))
            .build(&event_loop)
            .map_err(|e| format!("Could not open a window: {e}"))?;
        let window = Rc::new(window);

        let scale = window.scale_factor();
        let size = window.inner_size();
        let chrome_rect = rect(0, 0, size.width.max(1), chrome_height(scale));

        let context = Rc::new(RefCell::new(wry::WebContext::new(Some(data_dir()))));
        let chrome_view = build_chrome(&context, &window, &proxy, &shared, chrome_rect)?;

        let app = Rc::new(RefCell::new(App {
            shared,
            window,
            chrome: chrome_view,
            context,
            proxy,
            tabs: Vec::new(),
            active: None,
            next_id: 0,
            closed: Vec::new(),
            menu_open: false,
            fullscreen: false,
            zoom: 1.0,
            scale,
            size,
            modifiers: tao::keyboard::ModifiersState::empty(),
        }));

        create_tab(&app, &start_url)?;
        relayout(&app);

        event_loop.run(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            match event {
                Event::WindowEvent { event, .. } => match event {
                    WindowEvent::CloseRequested => {
                        app.borrow().shared.save();
                        *control_flow = ControlFlow::Exit;
                    }
                    WindowEvent::Resized(size) => {
                        app.borrow_mut().size = size;
                        relayout(&app);
                    }
                    WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                        let size = app.borrow().window.inner_size();
                        {
                            let mut state = app.borrow_mut();
                            state.scale = scale_factor;
                            // The new size is applied after this event returns,
                            // so read the window, not the cached size.
                            state.size = size;
                        }
                        relayout(&app);
                    }
                    WindowEvent::ModifiersChanged(modifiers) => {
                        app.borrow_mut().modifiers = modifiers;
                    }
                    WindowEvent::KeyboardInput { event, .. }
                        if event.state == ElementState::Pressed =>
                    {
                        // When no page view holds focus — right after a menu
                        // closes, say — the keys arrive here instead of in the
                        // pages' scripts.
                        let action = app.borrow().shortcut_for(&event);
                        if let Some(action) = action {
                            handle(&app, UserEvent::Action(action), control_flow);
                        }
                    }
                    _ => {}
                },
                Event::UserEvent(event) => handle(&app, event, control_flow),
                _ => {}
            }
        })
    }

    /// Where WebView2 keeps its profile. An explicit path matters on Windows:
    /// a bundled Quakon often lives in `Program Files`, which is read-only.
    fn data_dir() -> PathBuf {
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("quakon")
            .join("webview")
    }

    /// The chrome strip's height, in physical pixels.
    fn chrome_height(scale: f64) -> u32 {
        (chrome::HEIGHT * scale).round().max(1.0) as u32
    }

    /// A physical-pixel rectangle.
    ///
    /// Physical pixels are the one unit both backends agree on: WebView2 uses
    /// them directly and WKWebView converts them with its own scale factor.
    fn rect(x: i32, y: i32, width: u32, height: u32) -> wry::Rect {
        wry::Rect {
            position: wry::dpi::Position::Physical(wry::dpi::PhysicalPosition::new(x, y)),
            size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(
                width.max(1),
                height.max(1),
            )),
        }
    }

    /// Per-platform builder tweaks: dark WebView2 so sites get
    /// `prefers-color-scheme: dark` even before the injected stylesheet runs.
    #[cfg(windows)]
    fn platform_tweaks(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
        use wry::WebViewBuilderExtWindows;
        builder.with_theme(wry::Theme::Dark)
    }

    #[cfg(not(windows))]
    fn platform_tweaks(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
        builder
    }

    /// Answer a `quakon://` request.
    ///
    /// The chrome is served from `quakon://chrome`; everything else is an
    /// internal page. On Windows the page's own `quakon://` links are rewritten
    /// so the engine intercepts them, since WebView2 hands unknown schemes to
    /// the shell.
    fn serve(shared: &Arc<Shared>, uri: &str) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
        let html = if uri.starts_with(chrome::ROUTE) {
            chrome::html()
        } else {
            state::native_html(internal_response(uri, shared))
        };

        wry::http::Response::builder()
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Cache-Control", "no-store")
            .body(std::borrow::Cow::Owned(html.into_bytes()))
            .unwrap_or_else(|_| {
                wry::http::Response::new(std::borrow::Cow::Borrowed(&[][..]))
            })
    }

    /// The chrome webview: the whole strip, plus the menus' IPC.
    ///
    /// It shares the tab context, so WebView2 creates one environment for the
    /// whole app — two environments on the same profile folder are rejected,
    /// and the default folder may be read-only next to the executable.
    fn build_chrome(
        context: &Rc<RefCell<wry::WebContext>>,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        shared: &Arc<Shared>,
        bounds: wry::Rect,
    ) -> Result<WebView, String> {
        let proto_shared = Arc::clone(shared);
        let ipc_proxy = proxy.clone();

        let mut context = context.borrow_mut();
        let builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_url(state::native_url(chrome::ROUTE))
            .with_custom_protocol("quakon".into(), move |_id, request| {
                serve(&proto_shared, &request.uri().to_string())
            })
            .with_ipc_handler(move |request| {
                if let Some(event) = parse_ipc(request.body()) {
                    let _ = ipc_proxy.send_event(event);
                }
            })
            .with_bounds(bounds)
            .with_visible(true)
            .with_focused(false);

        let webview = platform_tweaks(builder)
            .build_as_child(window)
            .map_err(|e| format!("Could not create the window chrome: {e}"))?;
        drop(context);
        Ok(webview)
    }

    /// Open a new tab, show it, and return its id.
    fn create_tab(app: &Rc<RefCell<App>>, url: &str) -> Result<usize, String> {
        let (window, context, proxy, shared, size, scale, id) = {
            let mut app = app.borrow_mut();
            let id = app.next_id;
            app.next_id += 1;
            (
                Rc::clone(&app.window),
                Rc::clone(&app.context),
                app.proxy.clone(),
                Arc::clone(&app.shared),
                app.size,
                app.scale,
                id,
            )
        };

        let chrome_h = chrome_height(scale);
        let bounds = rect(
            0,
            chrome_h as i32,
            size.width,
            size.height.saturating_sub(chrome_h),
        );

        let proto_shared = Arc::clone(&shared);
        let ipc_proxy = proxy.clone();
        let title_proxy = proxy.clone();
        let load_proxy = proxy.clone();
        let open_proxy = proxy.clone();
        let download_shared = Arc::clone(&shared);

        let mut context = context.borrow_mut();
        let builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_user_agent(state::USER_AGENT)
            .with_devtools(true)
            .with_initialization_script(chrome::page_script())
            .with_url(state::native_url(url))
            .with_custom_protocol("quakon".into(), move |_id, request| {
                serve(&proto_shared, &request.uri().to_string())
            })
            .with_ipc_handler(move |request| {
                if let Some(event) = parse_ipc(request.body()) {
                    let _ = ipc_proxy.send_event(event);
                }
            })
            .with_document_title_changed_handler(move |title| {
                let _ = title_proxy.send_event(UserEvent::Title(id, title));
            })
            .with_on_page_load_handler(move |event, url| {
                let _ = load_proxy.send_event(UserEvent::Load {
                    id,
                    finished: matches!(event, PageLoadEvent::Finished),
                    url,
                });
            })
            .with_new_window_req_handler(move |url, _features| {
                // window.open() and target=_blank open a Quakon tab.
                let _ = open_proxy.send_event(UserEvent::OpenTab(url));
                wry::NewWindowResponse::Deny
            })
            .with_download_completed_handler(move |url, path, ok| {
                note_download_loose(&download_shared, url, path, ok);
            })
            // The page owns the keyboard, so keystrokes must not become
            // Edge-like browser shortcuts inside it — the injected script
            // turns the ones Quakon cares about into actions instead.
            .with_bounds(bounds)
            .with_visible(false)
            .with_focused(false);

        let builder = platform_tweaks(builder);

        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            builder.with_browser_accelerator_keys(false)
        };

        let webview = builder
            .build_as_child(&*window)
            .map_err(|e| format!("Could not create the page view: {e}"))?;
        drop(context);

        // A tab opened while the session is zoomed starts at the same zoom.
        let zoom = app.borrow().zoom;
        if (zoom - 1.0).abs() > f64::EPSILON {
            let _ = webview.zoom(zoom);
        }

        {
            let mut app = app.borrow_mut();
            app.tabs.push(Tab {
                id,
                webview,
                title: String::new(),
                url: url.to_string(),
            });
        }
        activate(app, id);
        Ok(id)
    }

    /// Show tab `id` and bring the chrome in step.
    fn activate(app: &Rc<RefCell<App>>, id: usize) {
        {
            let mut app = app.borrow_mut();
            if !app.tabs.iter().any(|tab| tab.id == id) {
                return;
            }
            app.active = Some(id);
            let menu_open = app.menu_open;
            for tab in &app.tabs {
                let _ = tab.webview.set_visible(!menu_open && tab.id == id);
            }
            if let Some(tab) = app.active_tab() {
                let _ = tab.webview.focus();
            }
        }
        push_state(app);
    }

    /// Close tab `id`, choosing a neighbour — or a fresh tab — to show next.
    fn close_tab(app: &Rc<RefCell<App>>, id: usize) {
        let (was_active, empty, next) = {
            let mut app = app.borrow_mut();
            let Some(index) = app.tabs.iter().position(|tab| tab.id == id) else {
                return;
            };
            let was_active = app.active == Some(id);
            let tab = app.tabs.remove(index);

            // Remember the tab so Ctrl+Shift+T can bring it back.
            if !tab.url.is_empty()
                && tab.url != "about:blank"
                && !state::is_internal(&tab.url)
            {
                app.closed.push(tab.url.clone());
                if app.closed.len() > 25 {
                    app.closed.remove(0);
                }
            }

            let empty = app.tabs.is_empty();
            if was_active {
                app.active = None;
            }
            let next = if was_active && !empty {
                Some(app.tabs[index.min(app.tabs.len() - 1)].id)
            } else {
                None
            };
            (was_active, empty, next)
        };

        if empty {
            let target = app.borrow().shared.new_tab_url();
            let _ = create_tab(app, &target);
            return;
        }

        if was_active {
            if let Some(id) = next {
                activate(app, id);
            }
        } else {
            push_state(app);
        }
    }

    /// Load `url` in the active tab, or in a new one if there is none.
    fn load_in_tab(app: &Rc<RefCell<App>>, url: &str) {
        let target = state::native_url(url);
        let loaded = {
            let app = app.borrow();
            match app.active_tab() {
                Some(tab) => {
                    let _ = tab.webview.load_url(&target);
                    let _ = tab.webview.focus();
                    true
                }
                None => false,
            }
        };
        if !loaded {
            let _ = create_tab(app, url);
        }
    }

    /// Run `f` with the active page view, if there is one.
    fn with_active<F: FnOnce(&WebView)>(app: &Rc<RefCell<App>>, f: F) {
        let app = app.borrow();
        if let Some(tab) = app.active_tab() {
            f(&tab.webview);
        }
    }

    /// Push the active tab's state into the chrome.
    fn push_state(app: &Rc<RefCell<App>>) {
        let state = {
            let app = app.borrow();
            app.shared.set_tab_count(app.tabs.len());

            let tabs: Vec<serde_json::Value> = app
                .tabs
                .iter()
                .map(|tab| {
                    let label = tab.strip_label();
                    json!({
                        "id": tab.id,
                        "label": label,
                        "badge": tab_badge(&label),
                        "active": app.active == Some(tab.id),
                        "url": tab.url,
                    })
                })
                .collect();

            let active = app.active_tab();
            let url = active.map(|tab| tab.url.clone()).unwrap_or_default();
            let title = active.map(|tab| tab.title.clone()).unwrap_or_default();
            let window_title = if title.trim().is_empty() {
                "Quakon".to_string()
            } else {
                format!("{title} — Quakon")
            };
            app.window.set_title(&window_title);

            json!({
                "tabs": tabs,
                "url": url,
                "bookmarked": !url.is_empty() && app.shared.is_bookmarked(&url),
                "window_title": window_title,
            })
        };

        let script = format!("if (window.quakon) window.quakon.update({state});");
        if let Err(error) = app.borrow().chrome.evaluate_script(&script) {
            log::debug!("Could not update the chrome: {error}");
        }
    }

    /// Recompute every view's bounds after a resize or DPI change.
    fn relayout(app: &Rc<RefCell<App>>) {
        let app = app.borrow();
        let width = app.size.width.max(1);
        let height = app.size.height.max(1);
        let chrome_h = chrome_height(app.scale).min(height);

        let chrome_rect = if app.menu_open {
            rect(0, 0, width, height)
        } else {
            rect(0, 0, width, chrome_h)
        };
        let _ = app.chrome.set_bounds(chrome_rect);

        let page_rect = rect(0, chrome_h as i32, width, height - chrome_h);
        for tab in &app.tabs {
            let _ = tab.webview.set_bounds(page_rect);
        }
    }

    /// Show or hide the menus, growing the chrome over the page area.
    ///
    /// App webviews are real native children, so a dropdown cannot paint over
    /// them. Growing the chrome strip and hiding the page gives the menus the
    /// whole window to open into, with none of the z-order trouble.
    fn set_menu(app: &Rc<RefCell<App>>, open: bool) {
        {
            let mut app = app.borrow_mut();
            if app.menu_open == open {
                return;
            }
            app.menu_open = open;
            let active = app.active;
            for tab in &app.tabs {
                let _ = tab
                    .webview
                    .set_visible(!open && Some(tab.id) == active);
            }
            let script = if open {
                "if (window.quakon) window.quakon.setExpanded(true);"
            } else {
                "if (window.quakon) window.quakon.setExpanded(false);"
            };
            let _ = app.chrome.evaluate_script(script);
        }
        relayout(app);

        if !open {
            with_active(app, |view| {
                let _ = view.focus();
            });
        }
    }

    /// Carry out one [`Action`]. Every entry point ends up here.
    fn perform_action(app: &Rc<RefCell<App>>, action: Action, control_flow: &mut ControlFlow) {
        match action {
            Action::NewTab => {
                let target = app.borrow().shared.new_tab_url();
                let _ = create_tab(app, &target);
            }
            Action::CloseTab => {
                if let Some(id) = app.borrow().active {
                    close_tab(app, id);
                }
            }
            Action::ReopenTab => {
                let url = app.borrow_mut().closed.pop();
                if let Some(url) = url {
                    let _ = create_tab(app, &url);
                }
            }
            Action::Quit => {
                app.borrow().shared.save();
                *control_flow = ControlFlow::Exit;
            }
            Action::Settings => load_in_tab(app, state::INTERNAL_SETTINGS),
            Action::History => load_in_tab(app, state::INTERNAL_HISTORY),
            Action::Bookmarks => load_in_tab(app, state::INTERNAL_BOOKMARKS),
            Action::Downloads => load_in_tab(app, state::INTERNAL_DOWNLOADS),
            Action::About => load_in_tab(app, state::INTERNAL_ABOUT),
            Action::Home => {
                let target = app.borrow().shared.lock_store().settings.homepage.clone();
                load_in_tab(app, &target);
            }
            Action::Back => with_active(app, |view| {
                let _ = view.go_back();
            }),
            Action::Forward => with_active(app, |view| {
                let _ = view.go_forward();
            }),
            Action::Reload => with_active(app, |view| {
                let _ = view.reload();
            }),
            Action::FocusAddress => {
                let app = app.borrow();
                let _ = app.chrome.focus();
                let _ = app
                    .chrome
                    .evaluate_script("if (window.quakon) window.quakon.focusAddress();");
            }
            Action::ToggleBookmark => toggle_bookmark(app),
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => {
                let next = {
                    let mut app = app.borrow_mut();
                    app.zoom = match action {
                        Action::ZoomIn => (app.zoom * 1.1).min(3.0),
                        Action::ZoomOut => (app.zoom / 1.1).max(0.4),
                        _ => 1.0,
                    };
                    app.zoom
                };
                with_active(app, |view| {
                    let _ = view.zoom(next);
                });
            }
            Action::FullScreen => {
                let now = {
                    let mut app = app.borrow_mut();
                    app.fullscreen = !app.fullscreen;
                    app.fullscreen
                };
                let window = Rc::clone(&app.borrow().window);
                window.set_fullscreen(if now {
                    Some(Fullscreen::Borderless(None))
                } else {
                    None
                });
            }
            Action::DevTools => with_active(app, |view| view.open_devtools()),
        }
    }

    /// Bookmark or un-bookmark the active page.
    fn toggle_bookmark(app: &Rc<RefCell<App>>) {
        let (url, title) = {
            let app = app.borrow();
            match app.active_tab() {
                Some(tab) => (tab.url.clone(), tab.title.clone()),
                None => return,
            }
        };
        if url.is_empty() || state::is_internal(&url) {
            return;
        }
        let title = if title.trim().is_empty() {
            url.clone()
        } else {
            title
        };
        {
            let app = app.borrow();
            app.shared.lock_store().toggle_bookmark(&url, &title);
            app.shared.save();
        }
        push_state(app);
    }

    /// Perform one event posted by a callback or the chrome.
    fn handle(app: &Rc<RefCell<App>>, event: UserEvent, control_flow: &mut ControlFlow) {
        match event {
            UserEvent::Action(action) => perform_action(app, action, control_flow),
            UserEvent::Navigate(text) => {
                let engine = app.borrow().shared.lock_store().settings.search_engine;
                let target = state::resolve_input(&text, engine);
                load_in_tab(app, &target);
            }
            UserEvent::Activate(id) => activate(app, id),
            UserEvent::Close(id) => close_tab(app, id),
            UserEvent::Menu(open) => set_menu(app, open),
            UserEvent::FocusPage => with_active(app, |view| {
                let _ = view.focus();
            }),
            UserEvent::Ready => push_state(app),
            UserEvent::OpenTab(url) => {
                let _ = create_tab(app, &url);
            }
            UserEvent::Title(id, title) => {
                let url = {
                    let mut app = app.borrow_mut();
                    match app.tabs.iter_mut().find(|tab| tab.id == id) {
                        Some(tab) => {
                            tab.title = title.clone();
                            tab.url.clone()
                        }
                        None => return,
                    }
                };
                app.borrow().shared.retitle(&url, &title);
                push_state(app);
            }
            UserEvent::Load {
                id,
                finished,
                url,
            } => {
                let url = state::logical_url(&url);
                let title = {
                    let mut app = app.borrow_mut();
                    match app.tabs.iter_mut().find(|tab| tab.id == id) {
                        Some(tab) => {
                            tab.url = url.clone();
                            if !finished {
                                tab.title.clear();
                            }
                            tab.title.clone()
                        }
                        None => return,
                    }
                };
                if finished {
                    app.borrow().shared.record_visit(&url, &title);
                }
                push_state(app);
            }
            UserEvent::ReloadSettings => {
                // A check or download finished while a settings page was open.
                for tab in &app.borrow().tabs {
                    if pages::canonical_route(&tab.url)
                        .eq_ignore_ascii_case(state::INTERNAL_SETTINGS)
                    {
                        let _ = tab.webview.evaluate_script("location.reload()");
                    }
                }
            }
        }
    }

    /// Decode a message from the chrome or a page's shortcut script.
    fn parse_ipc(body: &str) -> Option<UserEvent> {
        let message: serde_json::Value = serde_json::from_str(body).ok()?;
        let command = message.get("cmd")?.as_str()?;
        match command {
            "action" => Action::from_key(message.get("action")?.as_str()?).map(UserEvent::Action),
            "navigate" => Some(UserEvent::Navigate(
                message.get("text")?.as_str()?.to_string(),
            )),
            "activate" => Some(UserEvent::Activate(message.get("id")?.as_u64()? as usize)),
            "close" => Some(UserEvent::Close(message.get("id")?.as_u64()? as usize)),
            "menu" => Some(UserEvent::Menu(message.get("open")?.as_bool()?)),
            "focus-page" => Some(UserEvent::FocusPage),
            "ready" => Some(UserEvent::Ready),
            _ => None,
        }
    }

    /// Record a finished download, even when the engine cannot say where the
    /// file went (macOS never reports the path).
    fn note_download_loose(
        shared: &Arc<Shared>,
        url: String,
        path: Option<PathBuf>,
        ok: bool,
    ) {
        if !ok {
            return;
        }
        match path {
            Some(path) => note_download(shared, url, Some(path), ok),
            None => shared.lock_downloads().push(DownloadRow {
                url,
                path: String::new(),
                bytes: 0,
                done: true,
            }),
        }
    }

    /// One-letter badge for a tab, taken from its label.
    fn tab_badge(label: &str) -> String {
        label
            .trim()
            .chars()
            .find(|c| c.is_alphanumeric())
            .unwrap_or('•')
            .to_uppercase()
            .to_string()
    }
}

pub use platform::run;

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Arc<Shared> {
        Arc::new(Shared::new(Store::default()))
    }

    #[test]
    fn tab_initial_prefers_the_first_letter() {
        // Mirrors the badge logic in the GTK tab strip.
        let badge = |label: &str| {
            label
                .trim()
                .chars()
                .find(|c| c.is_alphanumeric())
                .unwrap_or('•')
                .to_uppercase()
                .to_string()
        };
        assert_eq!(badge("Example Domain"), "E");
        assert_eq!(badge("  rust"), "R");
        assert_eq!(badge(""), "•");
        assert_eq!(badge("—"), "•");
    }

    #[test]
    fn serves_internal_pages() {
        let shared = shared();
        assert!(internal_response("quakon://home", &shared).contains("lightweight browser"));
        assert!(internal_response("quakon://history/", &shared).contains("History"));
        assert!(internal_response("quakon://bookmarks", &shared).contains("Bookmarks"));
        assert!(internal_response("quakon://downloads", &shared).contains("Downloads"));
        assert!(internal_response("quakon://about", &shared).contains("Version"));
    }

    #[test]
    fn unknown_route_serves_home() {
        let shared = shared();
        assert!(internal_response("quakon://nope", &shared).contains("lightweight browser"));
    }

    #[test]
    fn settings_form_saves_engine() {
        let shared = shared();
        let html = internal_response("quakon://settings?engine=2", &shared);
        assert!(html.contains("Settings"));
        assert_eq!(shared.lock_store().settings.search_engine, 2);
    }

    #[test]
    fn settings_form_saves_homepage() {
        let shared = shared();
        internal_response("quakon://settings?home=https%3A%2F%2Fexample.com", &shared);
        assert_eq!(shared.lock_store().settings.homepage, "https://example.com");
    }

    #[test]
    fn clear_history_serves_settings_with_notice() {
        let shared = shared();
        shared.lock_store().visit("https://a.test", "A");
        let html = internal_response("quakon://settings?clear=1", &shared);
        assert!(html.contains("History cleared"));
        assert!(shared.lock_store().history.is_empty());
    }

    #[test]
    fn reset_serves_settings_with_notice() {
        let shared = shared();
        shared.lock_store().settings.search_engine = 3;
        let html = internal_response("quakon://settings?reset=1", &shared);
        assert!(html.contains("restored to their defaults"));
        assert_eq!(
            shared.lock_store().settings.search_engine,
            state::DEFAULT_ENGINE
        );
    }

    #[test]
    fn history_page_lists_visited_sites() {
        let shared = shared();
        shared.record_visit("https://example.test", "Example Domain");
        let html = internal_response("quakon://history", &shared);
        assert!(html.contains("example.test"));
        assert!(html.contains("Example Domain"));
    }

    #[test]
    fn late_title_updates_history() {
        let shared = shared();
        shared.record_visit("https://example.test", "");
        assert_eq!(shared.lock_store().history[0].title, "https://example.test");
        shared.retitle("https://example.test", "Example Domain");
        assert_eq!(shared.lock_store().history[0].title, "Example Domain");
    }

    #[test]
    fn downloads_page_lists_finished_downloads() {
        let shared = shared();
        shared.lock_downloads().push(DownloadRow {
            url: "https://example.test/file.bin".into(),
            path: "/tmp/file.bin".into(),
            bytes: 2048,
            done: true,
        });
        let html = internal_response("quakon://downloads", &shared);
        assert!(html.contains("file.bin"));
        assert!(html.contains("2.0 KB"));
    }

    #[test]
    fn internal_navigation_is_not_recorded() {
        let shared = shared();
        shared.record_visit("quakon://history", "History");
        assert!(shared.lock_store().history.is_empty());
    }

    #[test]
    fn tab_count_reaches_the_about_page() {
        let shared = shared();
        shared.set_tab_count(3);
        let html = internal_response("quakon://about", &shared);
        assert!(html.contains("<dd>3</dd>"));
    }

    #[test]
    fn new_tab_url_follows_settings() {
        let shared = shared();
        assert_eq!(shared.new_tab_url(), state::INTERNAL_HOME);
        shared.lock_store().settings.new_tab = state::NewTabPage::Blank;
        assert_eq!(shared.new_tab_url(), "about:blank");
    }

    #[test]
    fn open_tab_requests_are_taken_once() {
        let shared = shared();
        shared.request_open_tab("https://a.test".into());
        assert_eq!(shared.take_open_tab().as_deref(), Some("https://a.test"));
        assert_eq!(shared.take_open_tab(), None);
    }
}
