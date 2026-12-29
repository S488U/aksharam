<p align="center">
  <img src="assets/icons/aksharam-128.png" alt="Aksharam logo" width="80" height="80">
</p>

<h1 align="center">Aksharam (അ)</h1>

<p align="center">
  A fast, lightweight text editor built with Rust and GPUI.<br>
  <a href="#download">Download</a> ·
  <a href="#features">Features</a> ·
  <a href="#themes">Themes</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="https://github.com/S488U/aksharam/issues">Issues</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset="assets/screenshots/preview-light.png">
    <img src="assets/screenshots/preview-dark.png" width="100%" alt="Aksharam unmaximized over the desktop wallpaper showing the Notes sidebar, tabs, Markdown editor, and status pill">
  </picture>
</p>

<details>
<summary>Preview both Dark and Light themes</summary>

| Dark (`Charcoal Grey`) | Light (`Editorial Light`) |
| --- | --- |
| ![Aksharam Dark theme](assets/screenshots/preview-dark.png) | ![Aksharam Light theme](assets/screenshots/preview-light.png) |

</details>

Aksharam is a native desktop text editor for day-to-day writing and notes. Release builds open in under a second on Linux and work directly with plain `.txt` and `.md` files in any folder on your computer.

## Features

- **Multi-tab editing:** Reorderable tabs with drag-and-drop, middle-click close, right-click rename, and inline title editing.
- **Folder sidebar:** Browse a local folder as a tree with live file watching, quick search, and drag-and-drop file moving.
- **Markdown highlighting:** Styles `.md` files in place (bold, italic, strikethrough, inline code, blockquotes, lists, and Ctrl+click links) while keeping `.txt` files plain.
- **Clean interface:** Reading margins, auto-hiding scrollbars, edge-snapping window controls, `F11` fullscreen, and a compact Find & Replace bar.
- **Everyday basics:** Auto-save, session restore, remembers your last save folder, customizable keyboard shortcuts, and a Reduced Motion option.

## Themes

Includes 9 presets, `#RRGGBB` accent overrides, and a built-in Theme Builder:

- **Light:** Editorial Light · Warm Paper · Catppuccin Latte
- **Dark:** Charcoal Grey · Nord · Catppuccin Mocha · Gruvbox Dark · Dracula · Tokyo Night

## Download

Get the latest prebuilt release from [GitHub Releases](https://github.com/S488U/aksharam/releases/latest):

| Platform | File | Install |
| --- | --- | --- |
| **Arch Linux** | `aksharam-<version>-1-x86_64.pkg.tar.zst` | `sudo pacman -U aksharam-*.pkg.tar.zst` |
| **Debian / Ubuntu** | `aksharam_<version>_amd64.deb` | `sudo apt install ./aksharam_*_amd64.deb` |
| **Linux (AppImage)** | `Aksharam-<version>-x86_64.AppImage` | `chmod +x Aksharam-*.AppImage && ./Aksharam-*.AppImage` |
| **Windows (Installer)** | `Aksharam-<version>-setup-windows-x86_64.exe` | Run installer (per-user, Start Menu shortcut, optional Explorer menu & `.txt`/`.md` associations) |
| **Windows (Portable)** | `Aksharam-<version>-portable-windows-x86_64.exe` | Run directly without installing |

Linux release packages are built on Ubuntu 22.04 (`GLIBC 2.35`), so they work on Ubuntu 22.04+, Debian 12+, Arch Linux, and newer distributions.

> **Windows notes:** Release builds are currently unsigned, so Windows SmartScreen may show *"Windows protected your PC"* on first run — click **More info → Run anyway** if you downloaded the file from the official GitHub Releases page. On Windows 11, the optional **"Open with Aksharam"** context-menu entry appears under **Show more options**.

## Build from source

```bash
cargo test
cargo build --release
./target/release/aksharam
```

CLI flags: `--version`, `--about`, `--help`, and `[FILES...]` to open files at launch.

## Docs & License

- [Design System](docs/DESIGN_SYSTEM.md) · [Architecture](docs/ARCHITECTURE.md) · [Git Workflow](GIT.md)
- MIT License — Built by [S488U](https://github.com/S488U)
