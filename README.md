# Aksharam

> **Aksharam (`അ`)** — A fast, modern daily-use **Text Editor** built with Rust and GPUI.  
> Category: `Editor` · Type: `Text Editor` · Version: `0.1.0`

Repository: https://github.com/S488U/aksharam  
Issue Tracker: https://github.com/S488U/aksharam/issues

## Highlights

- **Fast Startup & Low Footprint**: Native Rust + GPUI desktop UI with client-side window decorations and `F11` fullscreen mode.
- **Multi-Tab Workflow**: Chrome-style folder tabs with drag-and-drop reordering, middle-click close, right-click rename, and inline editable title header.
- **Vault Explorer & Live Search**: Obsidian-style Vault folder tree with instant `notify` filesystem watching, quick search filter, deferred empty-note creation, and drag-and-drop moving.
- **Themes & Custom Accents**: Editorial Light, Warm Paper, Catppuccin, Charcoal Grey Dark, Nord, Dracula, Tokyo Night, Gruvbox, plus custom `#RRGGBB` accent and full Theme Builder.
- **Smart Saving & SSD-Safe Session Restore**: Debounced auto-save, `remember_last_save_dir` memory with configurable fallback folder, and crash-safe atomic session/draft persistence.
- **Lightweight Live Markdown**: Automatic inline Markdown styling (`bold`, `italic`, `strikethrough`, lists, blockquotes `>`, links) for `.md` files while keeping `.txt` plain.
- **Customizable Shortcuts & Accessibility**: Rebindable shortcuts, toggleable Reduced Motion animations, Fitts-law edge scrollbars, and edge-snapping window controls.

## Project Naming & Icon Convention

| Surface | Value | Purpose |
| --- | --- | --- |
| Brand Name | `Aksharam` | Window title, About view, `.desktop` `Name`, AppStream |
| Symbol / Logo | `അ` | Squircle app emblem (Malayalam letter *a*, representing script/letters) |
| Slug / Binary / Crate | `aksharam` | Cargo package name, CLI executable, `.desktop` `Icon`, deb/pacman pkg |
| Reverse-DNS App ID | `io.github.s488u.aksharam` | AppStream component ID, Flatpak/XDG integration |
| Desktop Category & Type | `Editor` / `Text Editor` | XDG `Categories=Utility;TextEditor;`, `GenericName=Text Editor` |
| Version Source | `Cargo.toml` (`0.1.0`) | Centralized in `src/brand.rs` via `env!("CARGO_PKG_VERSION")` |

### Icons (`assets/icons/`)
- `assets/icons/aksharam.png` — `512×512` master RGBA squircle emblem
- `assets/icons/aksharam-128.png` — `128×128` embedded in-app asset (`icons/aksharam.png`)
- `assets/icons/hicolor/{16,32,48,64,128,256,512}x.../apps/aksharam.png` — Linux FreeDesktop hicolor icon theme sizes
- `assets/icons/aksharam.ico` — Multi-resolution Windows icon (`16..256` px) embedded into `aksharam.exe` via `build.rs` and `packaging/windows/aksharam.rc`

## Build & Run

```bash
cargo test
cargo build --release
./target/release/aksharam
```

CLI flags:
- `--version` / `-v`: Print version and classification
- `--about`: Open directly to Settings → About
- `--help` / `-h`: Print CLI usage
- `[FILES...]`: Open one or more files at launch

## Packaging & Releases

On-demand & tagged cross-platform builds run via `.github/workflows/release.yml` (`.AppImage`, `.deb`, `.pkg.tar.zst`, and `.exe`).

Linux release binaries are built in an **Ubuntu 22.04 LTS (`GLIBC 2.35`)** container environment without bundling host GLIBC, ensuring compatibility across Ubuntu 22.04+, Debian 12+, Arch Linux, and newer distributions.

Local Linux packaging and verification scripts:

```bash
bash packaging/scripts/install-local.sh
bash packaging/scripts/build-deb.sh
bash packaging/scripts/build-pacman.sh
bash packaging/scripts/build-appimage.sh
bash packaging/scripts/check-glibc.sh target/release/aksharam 2.35
```

Arch Linux `PKGBUILD` is provided at `packaging/arch/PKGBUILD`.

## Documentation

- [Design System](docs/DESIGN_SYSTEM.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Git Workflow](GIT.md)

## License

MIT License — Built by [S488U](https://github.com/S488U).
