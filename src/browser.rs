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
    open_tab: Mutex<Option<String>>,
    /// Hosts where the ad blocker is switched off for this session.
    ///
    /// Deliberately not saved: the toggle is meant to be temporary, so a fresh
    /// start always blocks again.
    adblock_off: Mutex<Vec<String>>,
}

impl Shared {
    pub fn new(store: Store) -> Self {
        Self {
            store: Mutex::new(store),
            downloads: Mutex::new(Vec::new()),
            tabs: Mutex::new(1),
            open_tab: Mutex::new(None),
            adblock_off: Mutex::new(Vec::new()),
        }
    }

    /// Is the ad blocker on for `host`?
    pub fn adblock_on(&self, host: &str) -> bool {
        !self
            .adblock_off
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|off| off == host)
    }

    /// Turn the ad blocker on or off for `host`, for this session only.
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
    pub fn take_open_tab(&self) -> Option<String> {
        self.open_tab
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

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
}

/// Serve a `quakon://` request: apply any settings submission, then render.
fn internal_response(uri: &str, shared: &Shared) -> String {
    let route = pages::canonical_route(uri);

    if route.eq_ignore_ascii_case(state::INTERNAL_SETTINGS) {
        if let Some((_, query)) = uri.split_once('?') {
            let query = query.split('#').next().unwrap_or(query);
            let has = |needle: &str| query.split('&').any(|pair| pair == needle);

            if pages::apply_settings_query(&mut shared.lock_store(), query) {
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
    }

    shared.render_page(&route, None)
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
        let actions: Rc<RefCell<Option<Box<dyn Fn(menu::Action)>>>> =
            Rc::new(RefCell::new(None));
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
        if source.lookup(schema, true).is_none() {
            return None;
        }
        let settings = gtk::gio::Settings::new(schema);
        Some(settings.string(key).to_string())
    }

    /// Read an integer key from a GSettings schema, if the schema exists.
    #[cfg(target_os = "linux")]
    fn gsettings_int(schema: &str, key: &str) -> Option<i32> {
        use gtk::gio::prelude::*;

        let source = gtk::gio::SettingsSchemaSource::default()?;
        if source.lookup(schema, true).is_none() {
            return None;
        }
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
            Err(_) => {
                let image = gtk::Image::from_icon_name(Some("web-browser"), gtk::IconSize::Menu);
                image
            }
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
        let enabled = state::site_host(url).is_none_or(|host| shared.adblock_on(&host));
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
    use super::*;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoop};
    use tao::window::WindowBuilder;
    use wry::PageLoadEvent;

    /// Build the browser window and run the tao event loop.
    ///
    /// This backend opens a single window and page view; the tabbed chrome is
    /// implemented for the GTK backend.
    pub fn run(shared: Arc<Shared>, start_url: String) -> Result<(), String> {
        let event_loop = EventLoop::new();
        let window = WindowBuilder::new()
            .with_title("Quakon")
            .with_inner_size(tao::dpi::LogicalSize::new(1280.0, 840.0))
            .build(&event_loop)
            .map_err(|e| e.to_string())?;

        let shared_proto = Arc::clone(&shared);
        let shared_title = Arc::clone(&shared);
        let shared_load = Arc::clone(&shared);
        let shared_download = Arc::clone(&shared);

        let webview = wry::WebViewBuilder::new()
            .with_user_agent(state::USER_AGENT)
            .with_url(start_url.as_str())
            .with_devtools(true)
            .with_custom_protocol("quakon".into(), move |_id, request| {
                let html = internal_response(&request.uri().to_string(), &shared_proto);
                wry::http::Response::builder()
                    .header("Content-Type", "text/html; charset=utf-8")
                    .body(std::borrow::Cow::<'static, [u8]>::Owned(html.into_bytes()))
                    .unwrap_or_else(|_| {
                        wry::http::Response::new(std::borrow::Cow::Borrowed(&[][..]))
                    })
            })
            .with_document_title_changed_handler(move |title| {
                shared_title.retitle("", &title);
            })
            .with_on_page_load_handler(move |event, url| match event {
                PageLoadEvent::Started => {}
                PageLoadEvent::Finished => shared_load.record_visit(&url, ""),
            })
            .with_new_window_req_handler(|_url, _features| wry::NewWindowResponse::Deny)
            .with_download_completed_handler(move |url, path, ok| {
                note_download(&shared_download, url, path, ok);
            })
            .build(&window)
            .map_err(|e| e.to_string())?;

        let _webview = webview;
        let shared_loop = Arc::clone(&shared);

        event_loop.run(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            if let Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } = event
            {
                shared_loop.save();
                *control_flow = ControlFlow::Exit;
            }
        })
    }
}

pub use platform::run;

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Shared {
        Shared::new(Store::default())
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
