//! The palette, measured off the reference the user supplied.
//!
//! Every value here is a pixel read from that screenshot, not a colour chosen
//! to resemble it. The background is `#212939`; the accent is the button's
//! `#9452E6`; the ink is `#F7FFFF`; the two greys are the subtitle's
//! `#7E7E8B` and the footer's `#5A6370`.
//!
//! The navy is worth noting: MacPad++'s own brand navy is `#232B38`, three
//! steps away. The reference and the brand are the same colour within
//! measurement, so matching the picture does not cost the brand anything.

use egui::Color32;

pub const BG: Color32 = Color32::from_rgb(0x21, 0x29, 0x39);
pub const INK: Color32 = Color32::from_rgb(0xF7, 0xFF, 0xFF);
pub const DIM: Color32 = Color32::from_rgb(0x7E, 0x7E, 0x8B);
pub const MUTED: Color32 = Color32::from_rgb(0x5A, 0x63, 0x70);
pub const ACCENT: Color32 = Color32::from_rgb(0x94, 0x52, 0xE6);
/// The accent, pressed: the reference's darker purple, `#874CD0`.
pub const ACCENT_DOWN: Color32 = Color32::from_rgb(0x87, 0x4C, 0xD0);
/// The accent, hovered. Halfway between the two measured purples.
pub const ACCENT_UP: Color32 = Color32::from_rgb(0x8D, 0x4F, 0xDB);

// The logo's lavenders, lightest to darkest, as sampled from the mark:
// #ECDBFE, #D1AEF5, #C4A2F1, #B88AEE, #854BCC. They are baked into
// tools/artwork/logo.png by make_logo.py, so the window has no use for them
// and they are not declared as constants that nothing reads.

/// MacPad++'s own orange, the one the app's tray icon and the brand gear use
/// (app/src/tray.rs: 0xCF, 0x57, 0x1B). It belongs to the wordmark's pluses.
pub const BRAND_ORANGE: Color32 = Color32::from_rgb(0xCF, 0x57, 0x1B);
/// The orange, hovered. Lightened the same proportion the purple's two
/// measured shades differ by, so the two modes respond to the pointer alike.
pub const BRAND_ORANGE_UP: Color32 = Color32::from_rgb(0xE4, 0x6C, 0x2C);
/// The orange, as a track behind a bar. Darkened, not lightened: a track has
/// to sit under the fill, the way ACCENT_DOWN sits under ACCENT.
pub const BRAND_ORANGE_DOWN: Color32 = Color32::from_rgb(0x9C, 0x40, 0x13);

/// The window, at the reference's proportions.
pub const WINDOW: egui::Vec2 = egui::vec2(720.0, 560.0);
