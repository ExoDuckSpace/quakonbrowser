//! The application menu, as data.
//!
//! This file is GTK-free so every platform can share it: Linux builds native
//! GTK menus from it (`menu.rs`), and the Windows/macOS chrome renders the same
//! lists as HTML. An action means the same thing everywhere; only the widget
//! that carries it differs.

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
    /// Every action, in menu order. Used to render the full menu on platforms
    /// that build it from HTML.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub const ALL: &'static [Action] = &[
        Action::NewTab,
        Action::CloseTab,
        Action::ReopenTab,
        Action::Quit,
        Action::Settings,
        Action::History,
        Action::Bookmarks,
        Action::Downloads,
        Action::About,
        Action::Home,
        Action::Back,
        Action::Forward,
        Action::Reload,
        Action::FocusAddress,
        Action::ZoomIn,
        Action::ZoomOut,
        Action::ZoomReset,
        Action::FullScreen,
        Action::ToggleBookmark,
        Action::DevTools,
    ];

    /// The name the HTML chrome sends back over IPC.
    pub fn key(self) -> &'static str {
        match self {
            Action::NewTab => "new-tab",
            Action::CloseTab => "close-tab",
            Action::ReopenTab => "reopen-tab",
            Action::Quit => "quit",
            Action::Settings => "settings",
            Action::History => "history",
            Action::Bookmarks => "bookmarks",
            Action::Downloads => "downloads",
            Action::About => "about",
            Action::Home => "home",
            Action::Back => "back",
            Action::Forward => "forward",
            Action::Reload => "reload",
            Action::FocusAddress => "focus-address",
            Action::ZoomIn => "zoom-in",
            Action::ZoomOut => "zoom-out",
            Action::ZoomReset => "zoom-reset",
            Action::FullScreen => "fullscreen",
            Action::ToggleBookmark => "toggle-bookmark",
            Action::DevTools => "devtools",
        }
    }

    /// Parse a name produced by [`Action::key`].
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    pub fn from_key(key: &str) -> Option<Action> {
        Self::ALL.iter().copied().find(|action| action.key() == key)
    }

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
    ///
    /// Written the way the key map is written — `Ctrl` on every platform — so
    /// the GTK menus, which only ever run on Linux, get exactly that.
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

    /// [`shortcut`](Self::shortcut) as the labels are actually drawn.
    ///
    /// The HTML chrome runs on macOS too, where `Ctrl+T` would name the wrong
    /// key: the same chords are ⌘T, ⇧⌘T and so on. The chords themselves do not
    /// change — only how they read.
    pub fn drawn_shortcut(self) -> Option<String> {
        let raw = self.shortcut()?;
        Some(if cfg!(target_os = "macos") {
            raw.replace("Ctrl+Shift+", "⇧⌘")
                .replace("Ctrl+", "⌘")
                .replace("Alt+", "⌥")
        } else {
            raw.to_string()
        })
    }

    /// A separate group of actions, drawn with a divider between groups.
    pub(crate) fn group(self) -> u8 {
        use Action::*;
        match self {
            NewTab | CloseTab | ReopenTab | Quit => 0,
            Back | Forward | Reload | Home | FocusAddress | ToggleBookmark => 1,
            History | Bookmarks | Downloads => 2,
            ZoomIn | ZoomOut | ZoomReset | FullScreen | DevTools => 3,
            Settings | About => 4,
        }
    }

    /// True when this action starts a new group and deserves a divider above it.
    pub fn starts_group(self, previous: Option<Action>) -> bool {
        previous.is_some_and(|previous| previous.group() != self.group())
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
        items: &[Action::Reload, Action::FullScreen, Action::DevTools],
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

/// The everyday actions in the three-dot menu.
pub const COMPACT_MENU: &[Action] = &[
    Action::NewTab,
    Action::CloseTab,
    Action::History,
    Action::Bookmarks,
    Action::Downloads,
    Action::Settings,
    Action::About,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_are_unique() {
        for action in Action::ALL {
            assert_eq!(Action::from_key(action.key()), Some(*action));
        }
        for (index, action) in Action::ALL.iter().enumerate() {
            assert!(Action::ALL[index + 1..]
                .iter()
                .all(|other| other.key() != action.key()));
        }
        assert_eq!(Action::from_key("nope"), None);
    }

    #[test]
    fn every_menu_item_is_a_real_action() {
        for menu in MENUS {
            assert!(!menu.items.is_empty(), "{} is empty", menu.title);
        }
        for action in COMPACT_MENU {
            assert!(Action::ALL.contains(action));
        }
    }

    #[test]
    fn drawn_shortcuts_use_this_platforms_keys() {
        // `shortcut()` is the key map's spelling; `drawn_shortcut()` is what the
        // HTML chrome prints, and it must not say Ctrl on a Mac.
        assert_eq!(Action::NewTab.shortcut(), Some("Ctrl+T"));
        let drawn = Action::NewTab.drawn_shortcut().unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!(drawn, "⌘T");
            assert_eq!(Action::ReopenTab.drawn_shortcut().unwrap(), "⇧⌘T");
            assert_eq!(Action::Home.drawn_shortcut().unwrap(), "⌥Home");
            assert_eq!(Action::Back.drawn_shortcut().unwrap(), "⌥←");
        } else {
            assert_eq!(drawn, "Ctrl+T");
            assert_eq!(Action::ReopenTab.drawn_shortcut().unwrap(), "Ctrl+Shift+T");
            assert_eq!(Action::Home.drawn_shortcut().unwrap(), "Alt+Home");
        }
        // Keys with no modifier are the same everywhere.
        assert_eq!(Action::FullScreen.drawn_shortcut().unwrap(), "F11");
        assert_eq!(Action::Bookmarks.drawn_shortcut(), None);
    }
}
