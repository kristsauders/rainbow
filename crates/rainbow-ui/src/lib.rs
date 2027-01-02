//! Presentation assets for the server-rendered Rainbow UI.
//! Pages, templates and keyboard/reader behaviour live here so the HTTP
//! binary only wires routes and data. See docs/ui.md.

/// Styles for all layouts, themes and reader components.
pub const CSS: &str = include_str!("ui.css");
/// Client-side behaviour: theme/layout, reader sheet, keyboard, feedback.
/// Source modules live in `src/js/`; build.rs concatenates them (name
/// order, one IIFE wrapper) into the single served asset.
pub const JS: &str = include_str!(concat!(env!("OUT_DIR"), "/ui.js"));
/// Home-screen web app (owner 2027-01-01): manifest, icons and the head
/// hooks that make "Add to Home Screen" work on iOS and Chrome. The icons
/// draw the favicon design (rounded slate tile, two bars) at install sizes.
/// The manifest is brand-swapped at compile time (C24): the cloud build
/// embeds the Meadow News manifest, the local build the Rainbow one, the
/// same way render.rs swaps BRAND.
#[cfg(feature = "cloud")]
pub const PWA_MANIFEST: &str = include_str!("pwa/manifest-cloud.webmanifest");
#[cfg(not(feature = "cloud"))]
pub const PWA_MANIFEST: &str = include_str!("pwa/manifest.webmanifest");
pub const PWA_ICON_SVG: &str = include_str!("pwa/icon.svg");
pub const PWA_ICON_192: &[u8] = include_bytes!("pwa/icon-192.png");
pub const PWA_ICON_512: &[u8] = include_bytes!("pwa/icon-512.png");
pub const PWA_APPLE_ICON: &[u8] = include_bytes!("pwa/apple-touch-icon.png");
/// The head fragment every page carries for home-screen installs.
pub const PWA_HEAD: &str = concat!(
    "<link rel=\"manifest\" href=\"/assets/manifest.webmanifest\">",
    "<meta name=\"theme-color\" content=\"#27272a\">",
    "<link rel=\"apple-touch-icon\" href=\"/assets/apple-touch-icon.png\">",
    "<meta name=\"mobile-web-app-capable\" content=\"yes\">",
    "<meta name=\"apple-mobile-web-app-capable\" content=\"yes\">",
    "<meta name=\"apple-mobile-web-app-status-bar-style\" content=\"default\">"
);
