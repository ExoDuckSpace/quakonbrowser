//! The application menu bar and the three-dot "menu" button.
//!
//! The menu contents live in `actions.rs` (GTK-free, shared with the Windows
//! and macOS chrome); this file only draws them with GTK widgets.

use gtk::prelude::*;

pub use crate::actions::{Action, MENUS};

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
    for action in crate::actions::COMPACT_MENU {
        if last_group.is_some_and(|group| group != action.group()) {
            let separator = gtk::Separator::new(gtk::Orientation::Horizontal);
            separator.style_context().add_class("menu-divider");
            list.pack_start(&separator, false, false, 0);
        }
        last_group = Some(action.group());

        let on_action = std::rc::Rc::clone(&on_action);
        let closer = popover.clone();
        let row = popover_row(*action, move || {
            closer.popdown();
            on_action(*action);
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
