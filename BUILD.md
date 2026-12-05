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
```

Release build (small, LTO, stripped):

```bash
cargo build --release
./target/release/quakon
```

## Tests

```bash
cargo test
```

39 tests, no GUI libraries needed at runtime. They cover address-bar
resolution, the internal pages, the settings form, history/bookmark storage,
and the `quakon://` protocol handler.

Verified against the live web during development: loading `https://example.com`
records `Example Domain` in history, and a bare search phrase resolves to
DuckDuckGo and records the real result-page title.

## Windows / macOS

- **Windows**: needs the WebView2 runtime (preinstalled on Windows 11) and the
  MSVC build tools. `cargo run` should work as-is.
- **macOS**: needs Xcode command-line tools. `cargo run` should work as-is.

The Windows/macOS code path (`tao` + `wry`) is written against the same wry
0.58 API as the Linux path but has not been compiled on those platforms here.

---

## Project layout

```
src/
  main.rs      entry point; loads the store, resolves the start URL
  browser.rs   platform glue: window, WebView, toolbar, event wiring
  pages.rs     internal quakon:// pages (home, history, downloads,
               settings, bookmarks) and their stylesheet
  state.rs     address-bar resolution, search-engine table, internal routes
  storage.rs   persistent history / bookmarks / settings, byte and time formatting
```

## Where data lives

History, bookmarks and settings are stored as JSON:

- Linux: `~/.local/share/quakon/store.json`
- Windows: `%APPDATA%\quakon\store.json`
- macOS: `~/Library/Application Support/quakon/store.json`

Writes are atomic (temp file + rename) and happen after every navigation, so a
crash cannot truncate the store or lose the session's history.

## Notes on what was rebuilt

This is a rebuild from the recovered blueprint of the original Quakon. See
`RECOVERY-REPORT.md` for what survived and what had to be re-derived.

The original shipped a hand-written CSS/HTML/JS engine. That cannot render the
real web, so the rebuild delegates rendering to WebKitGTK while keeping the
original chrome, routes, search table, and German UI labels.

Deliberately **not** implemented: the "own internet" / anonymity network. It was
never built in the original (no networking or crypto crates were ever compiled),
and it is a separate research project from the browser itself.
