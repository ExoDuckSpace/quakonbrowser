
# 🦆 Quackon Browser

### *Written in Rust. No RAM for breakfast.*

[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Browser](https://img.shields.io/badge/Type-Experimental%20Browser-blue)](#)
[![Status](https://img.shields.io/badge/Status-Early%20Prototype-yellow)](#current-limitations)

</div>

---

Quackon is a small browser experiment made with **Rust** and **Wry**. It has tabs, an address bar, and basic navigation controls, with pages displayed using your system’s web engine.

> 🧪 A fun project to explore—not a replacement for Firefox or Chromium.

## ✨ Features

- 🗂️ Multiple tabs
- 🔎 Address bar for URLs and search terms
- ⬅️ Back and forward controls
- 🔄 Reload and home buttons
- 🦀 Written in Rust
- 🐧 GTK-hosted webview setup for Linux Wayland

## 🖼️ Screenshot

Add a screenshot of the app at `docs/screenshot.png` to display it here:

![Quackon Browser screenshot](docs/screenshot.png)

## 🛠️ Requirements

- Rust and Cargo
- GTK and WebKitGTK development libraries
- A supported desktop environment

On Debian, install the build dependencies:

```bash
sudo apt update
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev
