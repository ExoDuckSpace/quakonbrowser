# Building Quakon

Quakon is a lightweight Rust browser that uses the **system web engine** to
render the normal web:

| Platform | Window | Engine |
|---|---|---|
| Linux | GTK3 | WebKitGTK 4.1 |
| Windows | tao | WebView2 (Edge) |
| macOS | tao | WKWebView |

The Rust side provides the chrome: address bar, search-engine resolution,
history, bookmarks, downloads, and the internal `quakon://` pages.

---

## Linux: install the build dependencies (one time)

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev build-essential pkg-config
```

This is already installed on this machine and the project builds cleanly:

```
$ cargo build
    Finished `dev` profile [unoptimized + debuginfo] target(s)
```

## Build and run

```bash
cargo run                      # opens the home page
cargo run -- example.com       # opens a site
cargo run -- "rust browser"    # runs a search
cargo run -- --check-update    # asks GitHub what the newest release is
cargo run -- --dump quakon://settings   # prints a page as HTML, no display
```

Release build (small, LTO, stripped):

```bash
cargo build --release
./target/release/quakon
```

## Updates

Settings → **Updates** checks the public GitHub releases API for
`ExoDuckSpace/quakonbrowser` when the page is opened, and offers every package
the release ships. The package for the running platform is preselected, but
any one can be chosen.

Downloads go next to the binary as `<name>.new` when that directory is
writable, so installing is a rename; otherwise they land in
`<data dir>/quakon/updates/` and the page says where to move them. A download
published with a `sha256:` digest is verified before it is used.

Installing moves the running binary to `<name>.old` and puts the new one in its
place; the leftover is removed on the next start. **Quakon must then be
restarted** — a process cannot swap out the code it is running.

## Tests

```bash
cargo test
```

90 tests, no GUI libraries needed at runtime. They cover address-bar
resolution, the internal pages, the settings form, history/bookmark storage,
the `quakon://` protocol handler, the portable action/menu table, the blocker's
rule matching, the update checker, and the HTML chrome served on Windows and
macOS. The chrome's JavaScript is also checked separately — the shortcut map
and the chrome's DOM wiring are run under `node` against fixtures extracted
from `src/chrome.rs`.
Verified against the live web during development: loading `https://example.com`
records `Example Domain` in history, and a bare search phrase resolves to
DuckDuckGo and records the real result-page title.

## Windows / macOS

Windows and macOS use `tao` for the window and `wry` for the web views, with
the same architecture as Linux: one window, a chrome web view pinned to the
top, and one child web view per tab below it. The chrome is HTML drawn by a
web view (see `src/chrome.rs`), so the menus, tab strip, toolbar and address
bar are identical on every platform, and the page code in
`src/browser.rs` is one implementation rather than two.

- **Windows**: needs the WebView2 runtime (preinstalled on Windows 11) and the
  MSVC build tools. `cargo run` works as-is.
- **macOS**: needs the Xcode command-line tools. `cargo run` works as-is.

Two things are genuinely platform-specific and live behind `cfg`:

- `src/mac_menu.rs` installs a native `NSMenu` on macOS. AppKit dispatches
  ⌘C/⌘V/⌘X/⌘A/⌘Z and ⌘Q through *menu key equivalents* — with no main menu
  installed, those shortcuts never reach the WKWebView and copy/paste/quit
  silently do nothing. The menu also carries About/Hide/Minimize.
- Windows navigates through `webview.Navigate` (WebView2), which does not apply
  wry's `quakon://` → `http://quakon.*` URI rewrite the way in-page links do,
  so every programmatic navigation goes through `state::native_url` and the
  served internal pages through `state::native_html`.

**Known gap:** the ad/tracker blocker (`src/adblock.rs`) is WebKitGTK-only, so
Windows and macOS currently browse unfiltered. Both platform engines have a
blocking API (WebView2 `AddWebResourceRequestedFilter`, WKWebView
`WKContentRuleList`), but wiring them up needs a filter on every page request,
which is the same request stream `quakon://` navigation uses — that has to be
verified on the real runtime, not guessed at.

The Windows target is type-checked from this Linux host:

```
$ cargo check --target x86_64-pc-windows-gnu
    Finished `dev` profile
```

The macOS target type-checks here too, including `src/mac_menu.rs`, by
pointing `CC` at a stub that satisfies the Objective-C build helpers:

```
$ CC=/tmp/macshim/cc cargo check --target aarch64-apple-darwin
    Finished `dev` profile
```

That is a type check only. **Neither target has been built or run on real
hardware from here.** On each platform the remaining verification is: open the
window, load a site, use the menus, and check the platform's shortcuts
(⌘C/⌘V on macOS, Ctrl+C/Ctrl+V on Windows) reach the page.

---

## Project layout

```
src/
  main.rs      entry point; loads the store, resolves the start URL
  browser.rs   platform glue: window, WebViews, tabs, event loop
  chrome.rs    the HTML/CSS/JS chrome drawn on Windows and macOS
  mac_menu.rs  the native NSMenu macOS needs for its standard shortcuts
  actions.rs   the action + menu table shared by both chromes
  menu.rs      the GTK menu bar and toolbar built from that table
  pages.rs     internal quakon:// pages (home, history, downloads,
               settings, bookmarks) and their stylesheet
  state.rs     address-bar resolution, search-engine table, internal routes
  storage.rs   persistent history / bookmarks / settings, byte and time formatting
  adblock.rs   the request blocker and its rule format
  update.rs    GitHub release check, asset matching, in-app update download
```

## Where data lives

History, bookmarks and settings are stored as JSON:

- Linux: `~/.local/share/quakon/store.json`
- Windows: `%APPDATA%\quakon\store.json`
- macOS: `~/Library/Application Support/quakon/store.json`

Writes are atomic (temp file + rename) and happen after every navigation, so a
crash cannot truncate the store or lose the session's history.

## Notes on what was rebuilt

This is a rebuild from the recovered blueprint of the original Quakon.

The original shipped a hand-written CSS/HTML/JS engine. That cannot render the
real web, so the rebuild delegates rendering to WebKitGTK while keeping the
original chrome, routes and search table.

Deliberately **not** implemented: the "own internet" / anonymity network. It was
never built in the original (no networking or crypto crates were ever compiled),
and it is a separate research project from the browser itself.
