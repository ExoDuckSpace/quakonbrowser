//! The application menu bar and the three-dot "menu" button.
//!
//! Both drive the same actions, so the list is defined once here and wired to
//! whatever the running browser can do.

use gtk::prelude::*;

/// An action the chrome can perform.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    NewTab,
    CloseTab,
    ReopenTab,
    Quit,
    Settings,
    History,
    Bookmarks,
    Downloads,
    About,
    Home,
    Back,
    Forward,
    Reload,
    FocusAddress,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FullScreen,
    ToggleBookmark,
    DevTools,
}

impl Action {
    /// Human label, used by both menus.
    pub fn label(self) -> &'static str {
        match self {
            Action::NewTab => "New Tab",
            Action::CloseTab => "Close Tab",
            Action::ReopenTab => "Reopen Closed Tab",
            Action::Quit => "Quit",
            Action::Settings => "Settings",
            Action::History => "History",
            Action::Bookmarks => "Bookmarks",
            Action::Downloads => "Downloads",
            Action::About => "About Quakon",
            Action::Home => "Home Page",
            Action::Back => "Back",
            Action::Forward => "Forward",
            Action::Reload => "Reload",
            Action::FocusAddress => "Focus Address Bar",
            Action::ZoomIn => "Zoom In",
            Action::ZoomOut => "Zoom Out",
            Action::ZoomReset => "Actual Size",
            Action::FullScreen => "Full Screen",
            Action::ToggleBookmark => "Bookmark This Page",
            Action::DevTools => "Developer Tools",
        }
    }

    /// The keyboard shortcut shown beside the label, if there is one.
    pub fn shortcut(self) -> Option<&'static str> {
        Some(match self {
            Action::NewTab => "Ctrl+T",
            Action::CloseTab => "Ctrl+W",
            Action::ReopenTab => "Ctrl+Shift+T",
            Action::Quit => "Ctrl+Q",
            Action::Settings => "Ctrl+,",
            Action::History => "Ctrl+H",
            Action::Downloads => "Ctrl+J",
            Action::Home => "Alt+Home",
            Action::Back => "Alt+←",
            Action::Forward => "Alt+→",
            Action::Reload => "Ctrl+R",
            Action::FocusAddress => "Ctrl+L",
            Action::ZoomIn => "Ctrl++",
            Action::ZoomOut => "Ctrl+-",
            Action::ZoomReset => "Ctrl+0",
            Action::FullScreen => "F11",
            Action::ToggleBookmark => "Ctrl+D",
            Action::DevTools => "F12",
            _ => return None,
        })
    }

    /// A separate group of actions, drawn with a divider between groups.
    fn group(self) -> u8 {
        use Action::*;
        match self {
            NewTab | CloseTab | ReopenTab | Quit => 0,
            Back | Forward | Reload | Home | FocusAddress | ToggleBookmark => 1,
            History | Bookmarks | Downloads => 2,
            ZoomIn | ZoomOut | ZoomReset | FullScreen | DevTools => 3,
            Settings | About => 4,
        }
    }
}

/// A top-level menu: its title and the actions it lists.
pub struct Menu {
    pub title: &'static str,
    pub items: &'static [Action],
}

/// The full menu bar, in display order.
pub const MENUS: &[Menu] = &[
    Menu {
        title: "File",
        items: &[
            Action::NewTab,
            Action::CloseTab,
            Action::ReopenTab,
            Action::Quit,
        ],
    },
    Menu {
        title: "Edit",
        items: &[
            Action::FocusAddress,
            Action::ToggleBookmark,
            Action::ZoomIn,
            Action::ZoomOut,
            Action::ZoomReset,
        ],
    },
    Menu {
        title: "View",
        items: &[
            Action::Reload,
            Action::FullScreen,
            Action::DevTools,
        ],
    },
    Menu {
        title: "Go",
        items: &[
            Action::Back,
            Action::Forward,
            Action::Home,
            Action::History,
            Action::Downloads,
        ],
    },
    Menu {
        title: "Tabs",
        items: &[Action::NewTab, Action::CloseTab, Action::ReopenTab],
    },
    Menu {
        title: "Bookmarks",
        items: &[Action::ToggleBookmark, Action::Bookmarks],
    },
    Menu {
        title: "Tools",
        items: &[Action::Settings, Action::About],
    },
];

/// Build the menu bar.
///
/// `on_action` receives the chosen [`Action`]. GTK menus are declared as data,
/// so the same widget code serves both the bar and the three-dot button.
pub fn build_menu_bar<F>(on_action: F) -> gtk::MenuBar
where
    F: Fn(Action) + 'static,
{
    let bar = gtk::MenuBar::new();
    bar.style_context().add_class("menubar");
    let on_action = std::rc::Rc::new(on_action);

    for menu in MENUS {
        let item = gtk::MenuItem::with_label(menu.title);
        item.style_context().add_class("menu-item");

        // Each entry, with dividers between the action groups.
        let submenu = gtk::Menu::new();
        submenu.style_context().add_class("menu-dropdown");
        let mut last_group: Option<u8> = None;

        for action in menu.items {
            if last_group.is_some_and(|group| group != action.group()) {
                let separator = gtk::SeparatorMenuItem::new();
                submenu.append(&separator);
            }
            last_group = Some(action.group());

            let entry = menu_entry(*action);
            let on_action = std::rc::Rc::clone(&on_action);
            entry.connect_activate(move |_| on_action(*action));
            submenu.append(&entry);
        }

        item.set_submenu(Some(&submenu));
        // A `gtk::Menu` is a toplevel: `window.show_all()` never reaches it, and
        // GTK does not auto-show items added to it. Without this the dropdown
        // opens but every row stays invisible.
        submenu.show_all();
        bar.append(&item);
    }

    bar
}

/// One menu row: a label, and its shortcut right-aligned.
fn menu_entry(action: Action) -> gtk::MenuItem {
    let item = gtk::MenuItem::new();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_start(6);
    row.set_margin_end(6);

    let name = gtk::Label::new(Some(action.label()));
    name.set_halign(gtk::Align::Start);
    name.style_context().add_class("menu-name");

    row.pack_start(&name, true, true, 0);

    if let Some(shortcut) = action.shortcut() {
        let key = gtk::Label::new(Some(shortcut));
        key.style_context().add_class("menu-key");
        row.pack_start(&key, false, false, 0);
    }

    item.add(&row);
    item
}

/// Build the three-dot menu button.
///
/// Returns the button and the popover it opens, so callers can position it.
pub fn build_menu_button<F>(on_action: F) -> (gtk::MenuButton, gtk::Popover)
where
    F: Fn(Action) + 'static,
{
    let button = gtk::MenuButton::new();
    button.set_relief(gtk::ReliefStyle::None);
    button.style_context().add_class("tool");
    button.style_context().add_class("menu-button");
    button.set_tooltip_text(Some("Menu"));

    // Three dots, drawn with a label so no icon theme is needed.
    let dots = gtk::Label::new(Some("⋮"));
    dots.style_context().add_class("menu-dots");
    // Show it here: GTK does not show a child added to a `MenuButton` that is
    // already realised, and the button draws nothing without it.
    dots.show();
    button.add(&dots);

    let popover = gtk::Popover::new(Some(&button));
    popover.style_context().add_class("menu-popover");
    popover.set_position(gtk::PositionType::Bottom);

    let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list.style_context().add_class("menu-list");
    list.set_margin_top(6);
    list.set_margin_bottom(6);

    let on_action = std::rc::Rc::new(on_action);
    let mut last_group: Option<u8> = None;

    // The three-dot menu carries the everyday items only; the full menu bar has
    // everything.
    for action in [
        Action::NewTab,
        Action::CloseTab,
        Action::History,
        Action::Bookmarks,
        Action::Downloads,
        Action::Settings,
        Action::About,
    ] {
        if last_group.is_some_and(|group| group != action.group()) {
            let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
            separator.style_context().add_class("menu-divider");
            list.pack_start(&separator, false, false, 0);
        }
        last_group = Some(action.group());

        let on_action = std::rc::Rc::clone(&on_action);
        let closer = popover.clone();
        let row = popover_row(action, move || {
            closer.popdown();
            on_action(action);
        });
        list.pack_start(&row, false, false, 0);
    }

    popover.add(&list);
    // A popover's contents are laid out lazily and are not reached by the
    // window's `show_all()`, so show the list explicitly. Without this the
    // three-dot menu pops open with nothing in it.
    list.show_all();
    button.set_popover(Some(&popover));
    (button, popover)
}

/// A clickable row inside the three-dot popover.
fn popover_row<F>(action: Action, on_click: F) -> gtk::Button
where
    F: Fn() + 'static,
{
    let button = gtk::Button::new();
    button.set_relief(gtk::ReliefStyle::None);
    button.style_context().add_class("menu-row");

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_start(12);
    row.set_margin_end(12);
    row.set_margin_top(7);
    row.set_margin_bottom(7);

    let name = gtk::Label::new(Some(action.label()));
    name.set_halign(gtk::Align::Start);
    row.pack_start(&name, true, true, 0);

    if let Some(shortcut) = action.shortcut() {
        let key = gtk::Label::new(Some(shortcut));
        key.style_context().add_class("menu-key");
        row.pack_start(&key, false, false, 0);
    }

    button.add(&row);
    button.connect_clicked(move |_| on_click());
    button
}
