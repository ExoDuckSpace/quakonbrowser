//! The window chrome for Windows and macOS, drawn by a dedicated WebView.
//!
//! Linux builds its chrome from GTK widgets. `tao` has no widget toolkit, so on
//! Windows and macOS the same chrome — tab strip, toolbar, address bar, menu bar
//! — is rendered as HTML and CSS inside a webview of its own, pinned to the top
//! of the window. It talks to Rust over wry's IPC bridge and receives the active
//! tab's state through `window.quakon.update(...)`.
//!
//! The strip is exactly [`HEIGHT`] logical pixels tall. When a menu opens, Rust
//! grows this webview over the page area and hides the page view, so dropdowns
//! never have to fight the page for z-order.

use crate::actions::{Action, COMPACT_MENU, MENUS};
use serde_json::json;

/// Height of the chrome strip in logical pixels: menu bar 26 + tab row 38 +
/// toolbar 48. The page view starts right below it.
pub const HEIGHT: f64 = 112.0;

/// The address the chrome webview loads its own document from.
pub const ROUTE: &str = "quakon://chrome";

/// Build the chrome document, with the menu structure and the platform baked in.
pub fn html() -> String {
    let state = json!({
        "mac": cfg!(target_os = "macos"),
        "menus": MENUS
            .iter()
            .map(|menu| menu_json(menu.title, menu.items))
            .collect::<Vec<_>>(),
        "compact": menu_json("Menu", COMPACT_MENU),
    });
    HTML
        .replace("__STYLE__", STYLE)
        .replace("__STATE__", &state.to_string())
        .replace("__SCRIPT__", &script())
        // Tooltips name the keys for this platform: ⌘ on macOS, Ctrl elsewhere.
        .replace("__KEYS_NEWTAB__", &key_hint(Action::NewTab))
        .replace("__KEYS_BACK__", &key_hint(Action::Back))
        .replace("__KEYS_FORWARD__", &key_hint(Action::Forward))
        .replace("__KEYS_RELOAD__", &key_hint(Action::Reload))
        .replace("__KEYS_BOOKMARK__", &key_hint(Action::ToggleBookmark))
        .replace("__KEYS_HOME__", &key_hint(Action::Home))
}

/// The `" (⌘T)"` suffix for a tooltip, or nothing for an action with no key.
fn key_hint(action: Action) -> String {
    match action.drawn_shortcut() {
        Some(keys) => format!(" ({keys})"),
        None => String::new(),
    }
}

/// The initialization script injected into every page view: it makes pages dark
/// and gives them the same keyboard shortcuts as the Linux build.
pub fn page_script() -> String {
    let css = serde_json::to_string(crate::state::DARK_PAGE_CSS)
        .unwrap_or_else(|_| "\"\"".to_string());
    // `replace` takes a pattern, not a literal string, so build the prelude by
    // hand rather than risk `__CSS__` never matching.
    let prelude = PAGE_PRELUDE.replacen("__CSS__", &css, 1);
    format!("{prelude}{}{}", shortcuts_js(), PAGE_TAIL)
}

/// One menu, ready for the client-side renderer.
fn menu_json(title: &str, items: &[Action]) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = items
        .iter()
        .enumerate()
        .map(|(index, action)| {
            let divider = index > 0 && action.starts_group(Some(items[index - 1]));
            json!({
                "action": action.key(),
                "label": action.label(),
                "key": action.drawn_shortcut(),
                "divider": divider,
            })
        })
        .collect();

    json!({
        "id": title.to_ascii_lowercase().replace(' ', "-"),
        "title": title,
        "items": rows,
    })
}

/// The chrome's own script: menus, tabs, address bar, and shortcuts.
fn script() -> String {
    CHROME_JS.replace("__SHORTCUTS__", &shortcuts_js())
}

/// The keyboard mapping, shared by the chrome and every page view.
///
/// Page views are the focused window most of the time, and a child webview
/// swallows key events before the native window sees them, so the shortcuts
/// have to be handled inside the web content. Every branch maps to an
/// [`Action`], which Rust then performs — exactly as the GTK build does.
fn shortcuts_js() -> String {
    SHORTCUTS.replace(
        "__MAC__",
        if cfg!(target_os = "macos") {
            "true"
        } else {
            "false"
        },
    )
}

const PAGE_PRELUDE: &str = r#"(function () {
  // Quakon's own pages already ship a dark design; leave them untouched.
  // (`location.hostname` is `quakon.settings` on Windows and `settings` on
  // macOS and Linux, so match both shapes.) The shortcut listener below still
  // has to be installed there — Ctrl+T and friends must work on every page.
  var host = location.hostname || '';
  var internal = location.protocol === 'quakon:' || host.indexOf('quakon.') === 0;

  if (!internal) {
    var css = __CSS__;
    function paint() {
      try {
        var style = document.createElement('style');
        style.textContent = css;
        (document.head || document.documentElement).appendChild(style);
      } catch (e) {}
    }
    if (document.documentElement) { paint(); } else { document.addEventListener('DOMContentLoaded', paint); }
  }

  function send(message) {
    try { window.ipc.postMessage(JSON.stringify(message)); } catch (e) {}
  }
"#;

const PAGE_TAIL: &str = r#"
  document.addEventListener('keydown', function (event) {
    var action = quakonShortcut(event);
    if (!action) return;
    event.preventDefault();
    event.stopPropagation();
    send({ cmd: 'action', action: action });
  }, true);
})();"#;

const SHORTCUTS: &str = r#"
var MAC = __MAC__;

// Map a keydown to an action name, or null.
function quakonShortcut(event) {
  if (event.defaultPrevented || event.isComposing) return null;
  var mod = MAC ? event.metaKey : event.ctrlKey;
  var alt = event.altKey;
  var shift = event.shiftKey;

  switch (event.code) {
    case 'KeyT': if (mod) return shift ? 'reopen-tab' : 'new-tab'; break;
    case 'KeyW': if (mod) return 'close-tab'; break;
    case 'KeyL': if (mod) return 'focus-address'; break;
    case 'KeyR': if (mod) return 'reload'; break;
    case 'KeyD': if (mod) return 'toggle-bookmark'; break;
    case 'KeyH': if (mod) return 'history'; break;
    case 'KeyJ': if (mod) return 'downloads'; break;
    case 'KeyQ': if (mod) return 'quit'; break;
    case 'Comma': if (mod) return 'settings'; break;
    case 'Equal': case 'NumpadAdd': if (mod) return 'zoom-in'; break;
    case 'Minus': case 'NumpadSubtract': if (mod) return 'zoom-out'; break;
    case 'Digit0': case 'Numpad0': if (mod) return 'zoom-reset'; break;
    case 'ArrowLeft': if (alt) return 'back'; break;
    case 'ArrowRight': if (alt) return 'forward'; break;
    case 'Home': if (alt) return 'home'; break;
    case 'F11': return 'fullscreen';
    case 'F12': return 'devtools';
  }
  return null;
}
"#;

const CHROME_JS: &str = r#"
(function () {
  var QUAKON = window.QUAKON || {};
  var MAC = !!QUAKON.mac;

  var tabsBox = document.getElementById('tabs');
  var urlInput = document.getElementById('url');
  var starBtn = document.getElementById('star');
  var backdrop = document.getElementById('backdrop');

  var openId = null;
  var pending = null;
  var lastTabs = '';

  function send(message) {
    try { window.ipc.postMessage(JSON.stringify(message)); } catch (e) {}
  }
  function act(name) { send({ cmd: 'action', action: name }); }

  // A menu row was chosen: run its action and collapse the menu. This is a
  // named function so it can be hooked to both clicks and key presses.
  function choose(action) {
    act(action);
    close(true);
  }

  function el(tag, cls, text) {
    var node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined && text !== null) node.textContent = text;
    return node;
  }

__SHORTCUTS__

  // --- menu bar -----------------------------------------------------------
  function buildMenu(spec, slot) {
    var wrap = el('div', 'menu');
    var button = el('button', 'menu-btn', spec.title);
    button.type = 'button';

    var dropdown = el('div', 'dropdown');
    dropdown.dataset.id = spec.id;

    for (var i = 0; i < spec.items.length; i++) {
      var item = spec.items[i];
      if (item.divider) dropdown.appendChild(el('div', 'divider'));
      var row = el('div', 'row');
      row.appendChild(el('span', 'name', item.label));
      if (item.key) row.appendChild(el('span', 'key', item.key));
      row.addEventListener('click', (function (action) {
        return function (event) {
          event.stopPropagation();
          choose(action);
        };
      })(item.action));
      dropdown.appendChild(row);
    }

    button.addEventListener('click', function (event) {
      event.stopPropagation();
      toggle(spec.id, button, dropdown);
    });

    wrap.appendChild(button);
    wrap.appendChild(dropdown);
    slot.appendChild(wrap);
  }

  function toggle(id, button, dropdown) {
    if (openId === id) { close(true); return; }
    // Already expanded by another menu: just swap, no resize needed.
    if (openId) { show(id, button, dropdown); return; }
    pending = { id: id, button: button, dropdown: dropdown };
    send({ cmd: 'menu', open: true });
  }

  function show(id, button, dropdown) {
    hideAll();
    openId = id;
    button.classList.add('active');

    var rect = button.getBoundingClientRect();
    dropdown.classList.add('open');
    var width = dropdown.offsetWidth;
    var left = Math.min(rect.left, window.innerWidth - width - 8);
    dropdown.style.left = Math.max(8, left) + 'px';
    dropdown.style.top = (rect.bottom + 3) + 'px';
  }

  function hideAll() {
    var open = document.querySelectorAll('.dropdown.open');
    for (var i = 0; i < open.length; i++) open[i].classList.remove('open');
    var active = document.querySelectorAll('.menu-btn.active');
    for (var j = 0; j < active.length; j++) active[j].classList.remove('active');
    openId = null;
  }

  function close(notify) {
    if (!openId && !pending) return;
    pending = null;
    hideAll();
    document.body.classList.remove('expanded');
    if (notify) send({ cmd: 'menu', open: false });
  }

  // The chrome never navigates. A stray link, a form submit or a drop would
  // otherwise replace the chrome document with the page.
  document.addEventListener('click', function (event) {
    var anchor = event.target.closest && event.target.closest('a');
    if (anchor) event.preventDefault();
  }, true);
  document.addEventListener('submit', function (event) { event.preventDefault(); }, true);
  document.addEventListener('dragover', function (event) { event.preventDefault(); }, true);
  document.addEventListener('drop', function (event) { event.preventDefault(); }, true);

  var menuSlot = document.getElementById('menus');
  for (var m = 0; m < QUAKON.menus.length; m++) buildMenu(QUAKON.menus[m], menuSlot);
  buildMenu(QUAKON.compact, document.getElementById('compact-slot'));

  // Rust calls these; they are the only channel in the other direction.
  window.quakon = window.quakon || {};
  window.quakon.setExpanded = function (on) {
    if (on) {
      document.body.classList.add('expanded');
      if (pending) {
        var target = pending;
        pending = null;
        show(target.id, target.button, target.dropdown);
      }
    } else {
      close(false);
    }
  };
  window.quakon.focusAddress = function () {
    urlInput.focus();
    urlInput.select();
  };
  window.quakon.update = function (state) {
    var tabs = state.tabs || [];
    var signature = JSON.stringify(tabs);
    if (signature !== lastTabs) {
      lastTabs = signature;
      tabsBox.replaceChildren();
      for (var i = 0; i < tabs.length; i++) tabsBox.appendChild(tabNode(tabs[i]));
    }
    if (document.activeElement !== urlInput) urlInput.value = state.url || '';
    starBtn.textContent = state.bookmarked ? '★' : '☆';
    starBtn.classList.toggle('on', !!state.bookmarked);
    document.title = state.window_title || 'Quakon';
  };

  function tabNode(tab) {
    var pill = el('div', 'tab' + (tab.active ? ' active' : ''));
    pill.title = tab.url || tab.label;
    pill.appendChild(el('span', 'badge', tab.badge));
    pill.appendChild(el('span', 'label', tab.label));

    var close = el('button', 'close', '×');
    close.type = 'button';
    close.title = 'Close tab';
    close.addEventListener('click', function (event) {
      event.stopPropagation();
      send({ cmd: 'close', id: tab.id });
    });
    pill.appendChild(close);

    pill.addEventListener('click', function () {
      close(true);
      send({ cmd: 'activate', id: tab.id });
    });
    return pill;
  }

  // --- toolbar ------------------------------------------------------------
  var tools = document.querySelectorAll('[data-act]');
  for (var t = 0; t < tools.length; t++) {
    (function (node) {
      node.addEventListener('click', function (event) {
        event.preventDefault();
        choose(node.dataset.act);
      });
    })(tools[t]);
  }
  document.getElementById('newtab').addEventListener('click', function () { choose('new-tab'); });

  urlInput.addEventListener('focus', function () { urlInput.select(); });
  urlInput.addEventListener('keydown', function (event) {
    if (event.key === 'Enter') {
      event.preventDefault();
      var text = urlInput.value.trim();
      urlInput.blur();
      send({ cmd: 'navigate', text: text });
    } else if (event.key === 'Escape') {
      event.preventDefault();
      urlInput.blur();
      send({ cmd: 'focus-page' });
    }
  });

  // --- menus and shortcuts ------------------------------------------------
  backdrop.addEventListener('click', function () { close(true); });

  // Tell Rust the chrome is live, so it can push the first state.
  send({ cmd: 'ready' });

  document.addEventListener('click', function (event) {
    if (!openId && !pending) return;
    if (event.target.closest && event.target.closest('.menu')) return;
    close(true);
  });

  document.addEventListener('keydown', function (event) {
    if (event.key === 'Escape') {
      if (openId || pending) {
        event.preventDefault();
        close(true);
        return;
      }
      if (document.activeElement === urlInput) {
        event.preventDefault();
        urlInput.blur();
        send({ cmd: 'focus-page' });
        return;
      }
    }
    var action = quakonShortcut(event);
    if (!action) return;
    event.preventDefault();
    event.stopPropagation();
    // With a menu open, the shortcut behaves like picking that row.
    if (openId || pending) {
      choose(action);
    } else {
      act(action);
    }
  }, true);
})();
"#;

const HTML: &str = r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="color-scheme" content="dark">
<title>Quakon</title>
<style>__STYLE__</style>
</head>
<body>
<div id="chrome">
  <nav id="menubar">
    <span class="brand" aria-hidden="true">🦆</span>
    <div id="menus"></div>
  </nav>
  <div id="tabrow">
    <div id="tabs"></div>
    <button id="newtab" type="button" title="New tab__KEYS_NEWTAB__">+</button>
  </div>
  <div id="toolbar">
    <button class="tool" type="button" data-act="back" title="Back__KEYS_BACK__">←</button>
    <button class="tool" type="button" data-act="forward" title="Forward__KEYS_FORWARD__">→</button>
    <button class="tool" type="button" data-act="reload" title="Reload__KEYS_RELOAD__">⟳</button>
    <input id="url" type="text" spellcheck="false" autocomplete="off" autocapitalize="off"
           placeholder="Search or enter address">
    <button class="tool" type="button" id="star" data-act="toggle-bookmark"
            title="Bookmark this page__KEYS_BOOKMARK__">☆</button>
    <button class="tool" type="button" data-act="home" title="Home__KEYS_HOME__">⌂</button>
    <div id="compact-slot"></div>
  </div>
  <div id="backdrop"></div>
</div>
<script>window.QUAKON = __STATE__;</script>
<script>__SCRIPT__</script>
</body>
</html>
"#;

const STYLE: &str = r#"
*, *::before, *::after { box-sizing: border-box; }
html, body {
  margin: 0; height: 100%; overflow: hidden;
  background: #0b0e13;
  font-family: system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", sans-serif;
  color: #97a4b7; font-size: 12.5px;
  user-select: none; -webkit-user-select: none;
  cursor: default;
}
#chrome { display: flex; flex-direction: column; height: 112px; background: #0d1117; }

/* Menu bar: a quiet strip of text that lights up on hover. */
#menubar {
  height: 26px; flex: 0 0 26px; display: flex; align-items: center; gap: 2px;
  padding: 0 8px; background: #0d1117; border-bottom: 1px solid #191f29;
}
.brand { font-size: 14px; margin-right: 6px; }
#menus, #compact-slot { display: flex; align-items: center; }
.menu { position: relative; display: flex; }
menu-btn, .menu-btn {
  appearance: none; border: 0; background: transparent; color: #97a4b7;
  font: inherit; padding: 3px 9px; border-radius: 6px;
}
.menu-btn:hover, .menu-btn.active { background: #1a212c; color: #ffffff; }

.dropdown {
  position: fixed; display: none; min-width: 232px; padding: 5px;
  background: #141a23; border: 1px solid #232b39; border-radius: 10px;
  box-shadow: 0 14px 34px rgba(0, 0, 0, 0.5); z-index: 40;
}
.dropdown.open { display: block; }
.row {
  display: flex; align-items: baseline; gap: 14px;
  padding: 6px 9px; border-radius: 5px; color: #d9e1ec;
}
.row:hover { background: #232c3b; }
.row .key { margin-left: auto; color: #6f7d90; font-size: 11.5px; }
.divider { height: 1px; background: #232b39; margin: 4px 6px; }

/* Tab cards, Brave-style: inactive tabs are quiet, the active one is a filled
   rounded card that reads as part of the toolbar. */
#tabrow {
  height: 38px; flex: 0 0 38px; display: flex; align-items: center; gap: 4px;
  padding: 0 8px 4px; background: #0d1117;
}
#tabs {
  flex: 1; min-width: 0; display: flex; align-items: center; gap: 2px;
  overflow-x: auto; overflow-y: hidden; scrollbar-width: none;
}
#tabs::-webkit-scrollbar { display: none; }
.tab {
  flex: 0 1 190px; min-width: 110px; height: 32px;
  display: flex; align-items: center; gap: 7px;
  padding: 0 5px 0 8px; border-radius: 8px; color: #97a4b7;
}
.tab:hover { background: #1c2330; }
.tab.active { background: #2a3140; color: #f0f3f8; }
.tab.active:hover { background: #303848; }
.badge {
  flex: 0 0 16px; width: 16px; height: 16px; border-radius: 4px;
  display: flex; align-items: center; justify-content: center;
  background: #2a3444; color: #a9b8cd; font-size: 9px; font-weight: 700;
}
.tab.active .badge { background: #f2c14e; color: #1a1405; }
.tab .label { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.tab .close {
  appearance: none; border: 0; background: transparent; color: #7b8798;
  width: 18px; height: 18px; padding: 0; border-radius: 6px;
  font-size: 14px; line-height: 1; opacity: 0;
}
.tab:hover .close, .tab.active .close { opacity: 1; }
.tab .close:hover { background: #3a4356; color: #ffffff; }

#newtab {
  appearance: none; border: 0; background: transparent; color: #9aa7ba;
  font-size: 18px; height: 26px; padding: 2px 8px; border-radius: 8px;
}
#newtab:hover { background: #1c2330; color: #ffffff; }

/* Toolbar: navigation, a rounded address bar, and the everyday controls. */
#toolbar {
  height: 48px; flex: 0 0 48px; display: flex; align-items: center; gap: 4px;
  padding: 4px 10px 8px; background: #0d1117;
}
.tool {
  appearance: none; border: 0; background: transparent; color: #c3ccd9;
  font-size: 15px; line-height: 1; padding: 4px 10px; border-radius: 8px;
  min-height: 24px;
}
.tool:hover { background: #1c2330; color: #ffffff; }
#star.on { color: #f2c14e; }

#url {
  flex: 1; min-width: 60px; height: 30px; margin: 0 4px;
  background: #181e28; color: #eaeef5; border: 1px solid #232c3b;
  border-radius: 999px; padding: 0 16px;
  font: inherit; font-size: 12.5px; outline: none;
  user-select: text; -webkit-user-select: text;
}
#url::placeholder { color: #6f7d90; }
#url:focus { border-color: #f2c14e; background: #141a23; }

/* Dims the page area while a menu is open. */
#backdrop {
  position: fixed; left: 0; right: 0; top: 112px; bottom: 0;
  background: rgba(4, 7, 12, 0.45); display: none; z-index: 10;
}
body.expanded #backdrop { display: block; }
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_is_fully_substituted() {
        let html = html();
        assert!(html.contains("<!DOCTYPE html>"));
        assert!(!html.contains("__STYLE__"));
        assert!(!html.contains("__SCRIPT__"));
        assert!(!html.contains("__STATE__"));
        assert!(!html.contains("__SHORTCUTS__"));
        assert!(!html.contains("__MAC__"));
        assert!(!html.contains("__KEYS_"), "a tooltip placeholder was left in");
        // The menu structure really is in the document.
        assert!(html.contains("\"title\":\"File\""));
        assert!(html.contains("\"action\":\"toggle-bookmark\""));
        assert!(html.contains("window.QUAKON = "));
    }

    #[test]
    fn tooltips_name_this_platforms_keys() {
        let html = html();
        let back = if cfg!(target_os = "macos") { "⌥←" } else { "Alt+←" };
        assert!(
            html.contains(&format!("title=\"Back ({back})\"")),
            "back tooltip should read {back}"
        );
        let newtab = if cfg!(target_os = "macos") { "⌘T" } else { "Ctrl+T" };
        assert!(html.contains(&format!("title=\"New tab ({newtab})\"")));
        // Home has a shortcut, so its tooltip carries one too.
        assert!(html.contains("title=\"Home ("));
    }

    #[test]
    fn page_script_is_fully_substituted() {
        let js = page_script();
        assert!(!js.contains("__CSS__"));
        assert!(!js.contains("__MAC__"));
        // The stylesheet survives as a JS string literal, quotes and newlines.
        assert!(js.contains("color-scheme: dark"));
        assert!(js.contains("quakonShortcut"));
        assert!(js.contains("'focus-address'"));
    }

    #[test]
    fn shortcuts_are_platform_aware() {
        let js = shortcuts_js();
        if cfg!(target_os = "macos") {
            assert!(js.contains("var MAC = true;"));
        } else {
            assert!(js.contains("var MAC = false;"));
        }
    }

    #[test]
    fn route_is_an_internal_address() {
        assert_eq!(ROUTE, "quakon://chrome");
    }
}
