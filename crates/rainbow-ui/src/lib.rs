//! Presentation assets for the server-rendered Rainbow UI.
//! Pages, templates and keyboard/reader behaviour live here so the HTTP
//! binary only wires routes and data. See docs/ui.md.

/// Styles for all layouts, themes and reader components.
pub const CSS: &str = include_str!("ui.css");
/// Client-side behaviour: theme/layout, reader sheet, keyboard, feedback.
/// Source modules live in `src/js/`; build.rs concatenates them (name
/// order, one IIFE wrapper) into the single served asset.
pub const JS: &str = include_str!(concat!(env!("OUT_DIR"), "/ui.js"));
/// Design-study tab switching for /design (T41).
pub const DESIGN_JS: &str = include_str!("design.js");
/// Styles for the /design study (external: the CSP allows no inline styles).
pub const DESIGN_CSS: &str = include_str!("design.css");
