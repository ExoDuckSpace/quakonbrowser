//! The macOS menu bar.
//!
//! On macOS the menu bar is not decoration: ⌘C, ⌘V, ⌘X, ⌘A, ⌘Z and ⌘Q are key
//! equivalents that AppKit dispatches *through the menu*, not keys the web view
//! sees. Without a menu carrying those items, copying text inside a page and
//! pasting it into the address bar does nothing, and ⌘Q is a no-op.
//!
//! This file is only that: the standard application, edit and window menus.
//! Quakon's own commands live in the tab strip's HTML chrome, which draws the
//! same menus on Windows, so they are deliberately not duplicated here.
//!
//! The items use `nil` targets, so AppKit walks the responder chain and the
//! focused web view performs the edit action itself. Everything runs once, on
//! the main thread, before the event loop starts.

use std::ffi::CString;

use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::MainThreadOnly;
use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem, NSEventModifierFlags};
use objc2_foundation::{MainThreadMarker, NSString};

/// Install Quakon's application menu bar.
pub fn install() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let bar = NSMenu::new(mtm);

    // --- Quakon ------------------------------------------------------------
    // The first submenu is the application menu, whatever its title.
    let app_menu = NSMenu::new(mtm);
    app_menu.addItem(&item(mtm, "About Quakon", "orderFrontStandardAboutPanel:", ""));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&item(mtm, "Hide Quakon", "hide:", "h"));
    app_menu.addItem(&shifted(mtm, "Hide Others", "hideOtherApplications:", "h"));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&item(mtm, "Quit Quakon", "terminate:", "q"));
    let app_item = NSMenuItem::new(mtm);
    app_item.setSubmenu(Some(&app_menu));
    bar.addItem(&app_item);

    // --- Edit --------------------------------------------------------------
    // These are what make typing, selecting and correcting work: the web view
    // implements the actions, and the menu is how the key equivalents reach it.
    let edit_menu = NSMenu::new(mtm);
    edit_menu.setTitle(&NSString::from_str("Edit"));
    edit_menu.addItem(&item(mtm, "Undo", "undo:", "z"));
    edit_menu.addItem(&shifted(mtm, "Redo", "redo:", "z"));
    edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
    edit_menu.addItem(&item(mtm, "Cut", "cut:", "x"));
    edit_menu.addItem(&item(mtm, "Copy", "copy:", "c"));
    edit_menu.addItem(&item(mtm, "Paste", "paste:", "v"));
    edit_menu.addItem(&item(mtm, "Select All", "selectAll:", "a"));
    let edit_item = NSMenuItem::new(mtm);
    edit_item.setTitle(&NSString::from_str("Edit"));
    edit_item.setSubmenu(Some(&edit_menu));
    bar.addItem(&edit_item);

    // --- Window ------------------------------------------------------------
    let window_menu = NSMenu::new(mtm);
    window_menu.setTitle(&NSString::from_str("Window"));
    window_menu.addItem(&item(mtm, "Minimize", "performMiniaturize:", "m"));
    window_menu.addItem(&item(mtm, "Close Window", "performClose:", "w"));
    let window_item = NSMenuItem::new(mtm);
    window_item.setTitle(&NSString::from_str("Window"));
    window_item.setSubmenu(Some(&window_menu));
    bar.addItem(&window_item);

    // AppKit services "Window" for window cycling; tell it which menu it is.
    app.setWindowsMenu(Some(&window_menu));
    app.setMainMenu(Some(&bar));
}

/// A menu item that performs `action` on whatever the responder chain offers.
///
/// The target stays `nil` on purpose: a menu item with no target is validated
/// and sent down the responder chain, which is what lets the focused web view
/// handle `copy:` and friends.
fn item(mtm: MainThreadMarker, title: &str, action: &str, key: &str) -> Retained<NSMenuItem> {
    let entry = NSMenuItem::new(mtm);
    entry.setTitle(&NSString::from_str(title));
    // Safety: the selector names come from the literals below, which are all
    // real AppKit actions; the item's target stays `nil` so nothing local is
    // called through it.
    unsafe { entry.setAction(selector(action)) };
    entry.setKeyEquivalent(&NSString::from_str(key));
    entry
}

/// A menu item whose key equivalent needs Shift as well as ⌘.
fn shifted(mtm: MainThreadMarker, title: &str, action: &str, key: &str) -> Retained<NSMenuItem> {
    let entry = item(mtm, title, action, key);
    entry.setKeyEquivalentModifierMask(
        NSEventModifierFlags::Command | NSEventModifierFlags::Shift,
    );
    entry
}

/// Resolve an Objective-C selector from its name.
///
/// The names are literals in this file, so a malformed one is a bug here, not
/// input from anywhere; the empty selector is a safe stand-in if it ever
/// happens (the item then does nothing).
fn selector(name: &str) -> Option<Sel> {
    CString::new(name).ok().map(|name| Sel::register(&name))
}

/// Keeps the `MainThreadOnly` bound in scope for the `Retained` menu values.
#[allow(dead_code)]
fn _assert_main_thread_only<T: MainThreadOnly>(_: &Retained<T>) {}
