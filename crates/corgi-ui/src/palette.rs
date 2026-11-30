//! Semantic color palettes and theme modes for `corgi-ui`.
//!
//! Ships two cohesive themes tailored for long study sessions:
//! - **Warm Paper & Matcha** (Light): warm cream paper background with matcha green accents.
//! - **Midnight Café** (Dark): deep espresso/charcoal surfaces with warm amber & matcha accents.

use chrono::Timelike;
use egui::{Color32, Context, Id};

/// User-selectable theme preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    /// Warm Paper & Matcha light theme.
    #[default]
    Light,
    /// Midnight Café dark theme.
    Dark,
    /// Automatically switches to Dark between 18:00 and 06:00 local time, Light otherwise.
    Auto,
}

/// Concrete resolved luminance mode after evaluating [`ThemeMode::Auto`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResolvedTheme {
    Light,
    Dark,
}

impl ThemeMode {
    /// Returns `true` when the given 24-hour clock hour (`0..24`) maps to Dark mode (`18:00..06:00`).
    #[inline]
    pub const fn is_dark_at_hour(hour: u32) -> bool {
        hour >= 18 || hour < 6
    }

    /// Resolve this [`ThemeMode`] for an explicit local hour (`0..24`).
    #[inline]
    pub const fn resolve_at_hour(self, hour: u32) -> ResolvedTheme {
        match self {
            ThemeMode::Light => ResolvedTheme::Light,
            ThemeMode::Dark => ResolvedTheme::Dark,
            ThemeMode::Auto => {
                if Self::is_dark_at_hour(hour) {
                    ResolvedTheme::Dark
                } else {
                    ResolvedTheme::Light
                }
            }
        }
    }

    /// Resolve this [`ThemeMode`] using the current local wall-clock time.
    pub fn resolve(self) -> ResolvedTheme {
        match self {
            ThemeMode::Light => ResolvedTheme::Light,
            ThemeMode::Dark => ResolvedTheme::Dark,
            ThemeMode::Auto => {
                let hour = chrono::Local::now().hour();
                self.resolve_at_hour(hour)
            }
        }
    }
}

/// Full semantic color palette for `corgi-ui`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// `true` for Midnight Café (dark), `false` for Warm Paper & Matcha (light).
    pub is_dark: bool,

    // ── Surfaces ─────────────────────────────────────────────────────────────
    /// Root application canvas background.
    pub bg: Color32,
    /// Sidebars, toolbars, and secondary containers.
    pub surface: Color32,
    /// Elevated cards and content panels.
    pub card: Color32,
    /// Hover fills, input wells, and code blocks.
    pub surface_alt: Color32,
    /// Overlays: modals, popovers, toasts.
    pub elevated: Color32,

    // ── Borders ──────────────────────────────────────────────────────────────
    /// Subtle hairline border for cards and dividers.
    pub border: Color32,
    /// Stronger border for hovered/focused controls.
    pub border_strong: Color32,

    // ── Text ─────────────────────────────────────────────────────────────────
    /// Primary reading text.
    pub text: Color32,
    /// High-contrast headings and active labels.
    pub text_strong: Color32,
    /// Secondary captions and metadata.
    pub text_muted: Color32,
    /// Placeholders and disabled hints.
    pub text_faint: Color32,

    // ── Brand & Focus Accents ────────────────────────────────────────────────
    /// Primary brand accent (Matcha green in Light, Warm Amber in Dark).
    pub primary: Color32,
    /// Primary accent hover state.
    pub primary_hover: Color32,
    /// Primary accent active/pressed state.
    pub primary_active: Color32,
    /// Foreground text painted on top of `primary`.
    pub on_primary: Color32,
    /// Complementary secondary accent (Warm Amber / Matcha Sage).
    pub secondary: Color32,
    /// Focus ring, text selection, and active tab highlight.
    pub focus: Color32,

    // ── Semantic Status ──────────────────────────────────────────────────────
    /// Positive / completed state.
    pub success: Color32,
    /// Caution / due-soon state.
    pub warning: Color32,
    /// Destructive / overdue / error state.
    pub danger: Color32,
    /// Informational state.
    pub info: Color32,

    // ── Eisenhower Matrix Quadrant Accents ───────────────────────────────────
    /// Q1: Urgent & Important (Do First) — warm terracotta.
    pub q1_urgent_important: Color32,
    /// Q2: Not Urgent & Important (Schedule) — matcha sage.
    pub q2_not_urgent_important: Color32,
    /// Q3: Urgent & Not Important (Delegate) — warm honey amber.
    pub q3_urgent_not_important: Color32,
    /// Q4: Not Urgent & Not Important (Eliminate) — muted stone.
    pub q4_not_urgent_not_important: Color32,
}

impl Palette {
    /// **Warm Paper & Matcha** (Light theme).
    ///
    /// Soft cream paper canvas (`#FAF6EE`), crisp warm cards (`#FFFDF9`),
    /// matcha green primary accent (`#4A7C59`), and gentle terracotta/amber/sage
    /// quadrant accents designed to reduce eye strain during daytime study.
    pub const fn warm_paper_matcha() -> Self {
        Self {
            is_dark: false,

            bg: Color32::from_rgb(0xF6, 0xF1, 0xE7),
            surface: Color32::from_rgb(0xEE, 0xE7, 0xDA),
            card: Color32::from_rgb(0xFF, 0xFD, 0xF8),
            surface_alt: Color32::from_rgb(0xE8, 0xE0, 0xD1),
            elevated: Color32::from_rgb(0xFF, 0xFE, 0xFB),

            border: Color32::from_rgb(0xD8, 0xCE, 0xBC),
            border_strong: Color32::from_rgb(0xB8, 0xAB, 0x95),

            text: Color32::from_rgb(0x2B, 0x26, 0x20),
            text_strong: Color32::from_rgb(0x18, 0x15, 0x11),
            text_muted: Color32::from_rgb(0x68, 0x60, 0x54),
            text_faint: Color32::from_rgb(0x96, 0x8D, 0x7F),

            primary: Color32::from_rgb(0x4A, 0x7C, 0x59),
            primary_hover: Color32::from_rgb(0x3D, 0x69, 0x4B),
            primary_active: Color32::from_rgb(0x31, 0x55, 0x3D),
            on_primary: Color32::from_rgb(0xFF, 0xFD, 0xF8),
            secondary: Color32::from_rgb(0xC9, 0x84, 0x38),
            focus: Color32::from_rgb(0x4A, 0x7C, 0x59),

            success: Color32::from_rgb(0x3F, 0x7D, 0x52),
            warning: Color32::from_rgb(0xC6, 0x82, 0x26),
            danger: Color32::from_rgb(0xC4, 0x4E, 0x3F),
            info: Color32::from_rgb(0x4A, 0x76, 0x94),

            q1_urgent_important: Color32::from_rgb(0xC8, 0x5A, 0x44),
            q2_not_urgent_important: Color32::from_rgb(0x4A, 0x7C, 0x59),
            q3_urgent_not_important: Color32::from_rgb(0xC9, 0x8A, 0x2B),
            q4_not_urgent_not_important: Color32::from_rgb(0x83, 0x7B, 0x70),
        }
    }

    /// **Midnight Café** (Dark theme).
    ///
    /// Deep espresso-charcoal surfaces (`#181512`), warm mocha cards (`#26211C`),
    /// toasted amber & sage matcha accents for comfortable evening focus.
    pub const fn midnight_cafe() -> Self {
        Self {
            is_dark: true,

            bg: Color32::from_rgb(0x18, 0x15, 0x12),
            surface: Color32::from_rgb(0x20, 0x1C, 0x18),
            card: Color32::from_rgb(0x28, 0x23, 0x1E),
            surface_alt: Color32::from_rgb(0x32, 0x2C, 0x25),
            elevated: Color32::from_rgb(0x2F, 0x29, 0x23),

            border: Color32::from_rgb(0x42, 0x3A, 0x31),
            border_strong: Color32::from_rgb(0x5E, 0x52, 0x46),

            text: Color32::from_rgb(0xEC, 0xE5, 0xD8),
            text_strong: Color32::from_rgb(0xFA, 0xF5, 0xEC),
            text_muted: Color32::from_rgb(0xA6, 0x9B, 0x8C),
            text_faint: Color32::from_rgb(0x75, 0x6C, 0x60),

            primary: Color32::from_rgb(0xDF, 0x9A, 0x4E),
            primary_hover: Color32::from_rgb(0xEA, 0xAC, 0x64),
            primary_active: Color32::from_rgb(0xC9, 0x84, 0x38),
            on_primary: Color32::from_rgb(0x1A, 0x15, 0x10),
            secondary: Color32::from_rgb(0x7D, 0xB3, 0x8A),
            focus: Color32::from_rgb(0xDF, 0x9A, 0x4E),

            success: Color32::from_rgb(0x7D, 0xB3, 0x8A),
            warning: Color32::from_rgb(0xE8, 0xAE, 0x54),
            danger: Color32::from_rgb(0xE2, 0x72, 0x63),
            info: Color32::from_rgb(0x7C, 0xAE, 0xC9),

            q1_urgent_important: Color32::from_rgb(0xE4, 0x7A, 0x66),
            q2_not_urgent_important: Color32::from_rgb(0x7D, 0xB3, 0x8A),
            q3_urgent_not_important: Color32::from_rgb(0xE5, 0xB0, 0x5C),
            q4_not_urgent_not_important: Color32::from_rgb(0x94, 0x8B, 0x7F),
        }
    }

    /// Returns the palette matching a resolved theme.
    #[inline]
    pub const fn for_resolved(resolved: ResolvedTheme) -> Self {
        match resolved {
            ResolvedTheme::Light => Self::warm_paper_matcha(),
            ResolvedTheme::Dark => Self::midnight_cafe(),
        }
    }

    /// Returns the palette matching a [`ThemeMode`] (resolving `Auto` against local time).
    #[inline]
    pub fn for_mode(mode: ThemeMode) -> Self {
        Self::for_resolved(mode.resolve())
    }

    /// Accent color for an Eisenhower quadrant (`1..=4`).
    #[inline]
    pub const fn quadrant_color(&self, quadrant: u8) -> Color32 {
        match quadrant {
            1 => self.q1_urgent_important,
            2 => self.q2_not_urgent_important,
            3 => self.q3_urgent_not_important,
            _ => self.q4_not_urgent_not_important,
        }
    }

    fn storage_id() -> Id {
        Id::new("corgi_ui_palette")
    }

    /// Store this palette in `ctx` temp data for widgets to read.
    pub fn store(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Self::storage_id(), self));
    }

    /// Retrieve the active palette from `ctx`, falling back to `ctx.style().visuals.dark_mode`.
    pub fn of(ctx: &Context) -> Self {
        if let Some(p) = ctx.data(|d| d.get_temp::<Self>(Self::storage_id())) {
            return p;
        }
        if ctx.style().visuals.dark_mode {
            Self::midnight_cafe()
        } else {
            Self::warm_paper_matcha()
        }
    }
}

/// Return a copy of `color` with its alpha channel replaced by `alpha`.
#[inline]
pub fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}
