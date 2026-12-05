# Quakon

A lightweight Rust browser for the normal web.

Quakon wraps the platform's own web engine (WebKitGTK on Linux, WebView2 on
Windows, WKWebView on macOS) in a small Rust shell. You get a real browser with
real page rendering, plus Quakon's own chrome: address bar, search-engine
resolution, history, bookmarks, downloads, and internal pages.

## Status

Rebuilt from the recovered blueprint of the original project. The original
source was lost; see [RECOVERY-REPORT.md](RECOVERY-REPORT.md) for the full
forensics and [BUILD.md](BUILD.md) for build instructions.

It builds and runs: `cargo build`, `cargo test` (39 tests), and it loads real
websites and records them in history.

## Features

- **Normal web** — real HTML/CSS/JS via the system engine
- **Address bar** — knows URLs from search phrases (`example.com` vs `rust browser`)
- **Search engines** — DuckDuckGo, Google, Brave, Startpage
- **Internal pages** — `quakon://home`, `quakon://history`, `quakon://bookmarks`,
  `quakon://downloads`, `quakon://settings`
- **Persistent history and bookmarks** — JSON on disk, atomic writes, saved
  after every navigation
- **Downloads** — finished downloads are listed on `quakon://downloads`
- **Devtools** — enabled for development builds

## Quick start

```bash
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev build-essential pkg-config
cargo run
```

## Not included

The planned "own internet" / anonymity network. It was never implemented in the
original, and it is a separate research project from the browser. Nothing in this
codebase depends on it.
