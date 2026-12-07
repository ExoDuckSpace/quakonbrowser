# 🦀 Quackon Browser
<div align="center">
<br>

  
[![Website](https://img.shields.io/badge/🌍%20Website-1f6feb?style=for-the-badge)](https://dev.exoduck.space/quakon-browser/)
[![Download Now](https://img.shields.io/badge/%E2%AC%87%EF%B8%8F%20Download-1f6feb?style=for-the-badge)](https://github.com/ExoDuckSpace/quakonbrowser/releases/latest)
[![Version](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2FExoDuckSpace%2Fquakonbrowser%2Fmain%2FCargo.toml&query=%24.package.version&label=version&style=for-the-badge&color=orange)](https://github.com/ExoDuckSpace/quakonbrowser/releases/latest)
</br>

[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Browser](https://img.shields.io/badge/Type-Experimental%20Browser-blue)](#)
[![Status](https://img.shields.io/badge/Status-Early%20Prototype-yellow)](#-current-limitations)

---

A tiny browser experiment with a big duck-shaped personality.

**Quackon** is built with [Rust](https://www.rust-lang.org/). It brings together tabs, an address bar, and simple navigation controls, and is the perfect everyday alternative to Chrome, Firefox, Vivaldi and Brave.

> 🧪 A playful project for exploring browser development—not a replacement for Firefox or Chromium.

## ✨ Features

- 🗂️ **Multiple tabs** — keep your browsing organized
- 🔎 **Address bar** — enter a URL or search term
- ⬅️➡️ **Back and forward** — hop through your browsing history
- 🔄 **Reload and home** — quick access to the basics
- 📜 **History and bookmarks** — saved to disk, searchable, with a bookmark star in the toolbar
- ⬇️ **Downloads page** — every finished download in one list
- 🚫 **Ad and tracker blocking** — a built-in host ruleset, on by default, with a per-site switch in the toolbar (Linux)
- ⚙️ **Settings** — search engine, home page, new-tab page, history and home-page tiles, in `quakon://settings`
- 🔃 **Built-in updater** — checks GitHub for releases and installs the right package for your OS
- ⌨️ **Keyboard shortcuts** — Ctrl/⌘T, Ctrl/⌘W, Ctrl/⌘L, Alt+←/→ and the rest
- 🦀 **Built with Rust**
- 🐧 **Linux support** — GTK3 + WebKitGTK
- 🪟 **Windows support** — tao + WebView2
- 🍎 **macOS support** — tao + WKWebView

## 🖼️ A peek at Quackon

Place a screenshot at `docs/screenshot.png` to show the browser here:

![Quackon Browser screenshot](docs/screenshot.png)

## ⚠️ Current limitations

Quackon is an **early prototype**. Expect a small feature set and rough edges—it’s an experiment, not a full-featured daily browser.

- **Ad blocking is Linux-only.** The ruleset uses WebKitGTK's content-filter
  engine. Windows (WebView2) and macOS (WKWebView) have their own blocking APIs
  and work is unstarted, so those builds browse unfiltered.
- **Windows and macOS are built and type-checked but not yet exercised on real
  hardware** — see [BUILD.md](BUILD.md).

## 🦆 The idea

Keep it lightweight, keep it curious, and see what happens when a little Rust meets the web.
