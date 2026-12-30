//! Centralized brand, classification, and repository metadata for Aksharam.
//!
//! `APP_VERSION` is sourced directly from `Cargo.toml` at compile time via
//! `env!("CARGO_PKG_VERSION")` so every surface (About page, packaging metadata,
//! and build scripts) stays synchronized from a single source of truth.

pub const APP_NAME: &str = "Aksharam";
pub const APP_SLUG: &str = "aksharam";
pub const APP_SYMBOL: &str = "അ";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const APP_CATEGORY: &str = "Editor";
pub const APP_TYPE: &str = "Text Editor";
pub const APP_DESCRIPTION: &str =
    "A fast, modern daily-use Text Editor built with Rust and GPUI";

pub const APP_ID: &str = "io.github.s488u.aksharam";
pub const XDG_QUALIFIER: &str = "io";
pub const XDG_ORG: &str = "S488U";
pub const XDG_APP: &str = "Aksharam";

pub const LEGACY_XDG_QUALIFIER: &str = "io";
pub const LEGACY_XDG_ORG: &str = "sabbu";
pub const LEGACY_XDG_APP: &str = "NotePad";

pub const REPO_URL: &str = "https://github.com/S488U/aksharam";
pub const ISSUES_URL: &str = "https://github.com/S488U/aksharam/issues";
pub const LICENSE_URL: &str = "https://github.com/S488U/aksharam/blob/main/LICENSE";
pub const AUTHOR_HANDLE: &str = "S488U";
pub const AUTHOR_URL: &str = "https://github.com/S488U";

/// Returns the version string formatted for the About page (e.g. `"version 0.1.3"`).
#[cfg_attr(not(test), allow(dead_code))]
pub fn version_label() -> String {
    format!("version {APP_VERSION}")
}

/// Returns the theme-adaptive author credit prefix shown before the author link.
pub fn built_with_prefix(is_dark: bool) -> &'static str {
    if is_dark {
        "Built with 🤍 "
    } else {
        "Built with 🖤 "
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comes_from_cargo_toml() {
        assert_eq!(APP_VERSION, env!("CARGO_PKG_VERSION"));
        assert!(!APP_VERSION.is_empty());
        assert_eq!(version_label(), format!("version {APP_VERSION}"));
    }

    #[test]
    fn theme_adaptive_author_credit_switches_heart() {
        assert_eq!(built_with_prefix(false), "Built with 🖤 ");
        assert_eq!(built_with_prefix(true), "Built with 🤍 ");
    }

    #[test]
    fn brand_identity_and_links_match_spec() {
        assert_eq!(APP_NAME, "Aksharam");
        assert_eq!(APP_SLUG, "aksharam");
        assert_eq!(APP_SYMBOL, "അ");
        assert_eq!(APP_CATEGORY, "Editor");
        assert_eq!(APP_TYPE, "Text Editor");
        assert_eq!(REPO_URL, "https://github.com/S488U/aksharam");
        assert_eq!(ISSUES_URL, "https://github.com/S488U/aksharam/issues");
        assert_eq!(
            LICENSE_URL,
            "https://github.com/S488U/aksharam/blob/main/LICENSE"
        );
        assert_eq!(AUTHOR_URL, "https://github.com/S488U");
    }
}
