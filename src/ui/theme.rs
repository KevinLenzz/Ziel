//! Centralized colors and typography so new themes can be added in one place.
//!
//! Everything that draws or styles the UI should read from a [`Theme`] instead of
//! hard-coding colors or font sizes, so adding a theme is a data change, not a sweep.

use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};

/// Selectable look. The built-in default is split by brightness so the picker
/// can preview both variants; the rest are Catppuccin flavors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ThemeKind {
    #[default]
    #[serde(alias = "Default")]
    DefaultLight,
    DefaultDark,
    Latte,
    Frappe,
    Macchiato,
    Mocha,
}

impl ThemeKind {
    /// Every selectable theme, in picker order.
    pub(crate) fn all() -> [Self; 6] {
        [
            Self::DefaultLight,
            Self::DefaultDark,
            Self::Latte,
            Self::Frappe,
            Self::Macchiato,
            Self::Mocha,
        ]
    }

    /// Themes valid for the sidebar toggle's light slot.
    pub(crate) fn light_options() -> [Self; 2] {
        [Self::DefaultLight, Self::Latte]
    }

    /// Themes valid for the sidebar toggle's dark slot.
    pub(crate) fn dark_options() -> [Self; 4] {
        [
            Self::DefaultDark,
            Self::Frappe,
            Self::Macchiato,
            Self::Mocha,
        ]
    }

    pub(crate) fn dark(self) -> bool {
        matches!(
            self,
            Self::DefaultDark | Self::Frappe | Self::Macchiato | Self::Mocha
        )
    }

    /// Full product name for the card tooltip; short labels keep the picker
    /// readable when all six themes share one row.
    pub(crate) fn full_label(self) -> &'static str {
        match self {
            Self::DefaultLight => "Default Light",
            Self::DefaultDark => "Default Dark",
            Self::Latte => "Catppuccin Latte",
            Self::Frappe => "Catppuccin Frappe",
            Self::Macchiato => "Catppuccin Macchiato",
            Self::Mocha => "Catppuccin Mocha",
        }
    }

    /// Compact label used by theme cards and the toggle-preference rows. The
    /// surrounding caption supplies brightness context for the defaults.
    pub(crate) fn short_label(self) -> &'static str {
        match self {
            Self::DefaultLight => "Default Light",
            Self::DefaultDark => "Default Dark",
            Self::Latte => "Latte",
            Self::Frappe => "Frappe",
            Self::Macchiato => "Macchiato",
            Self::Mocha => "Mocha",
        }
    }

    pub(crate) fn palette(self) -> Palette {
        let rgb = |hex: u32| {
            Color32::from_rgb(
                (hex >> 16) as u8,
                ((hex >> 8) & 0xff) as u8,
                (hex & 0xff) as u8,
            )
        };
        match self {
            Self::DefaultLight => Palette::new(false),
            Self::DefaultDark => Palette::new(true),
            // Official Catppuccin palette: base / mantle / text / subtext0 / surface1.
            Self::Latte => Palette {
                paper: rgb(0xEFF1F5),
                sidebar: rgb(0xE6E9EF),
                ink: rgb(0x4C4F69),
                muted: rgb(0x6C6F85),
                divider: rgb(0xBCB0CC),
                accent: rgb(0xD20F39),
                accent_secondary: rgb(0x1E66F5),
                accent_tertiary: rgb(0xDF8E1D),
                shadow: rgb(0x4C4F69),
            },
            Self::Frappe => Palette {
                paper: rgb(0x303446),
                sidebar: rgb(0x292C3C),
                ink: rgb(0xC6D0F5),
                muted: rgb(0xA5ADCE),
                divider: rgb(0x51576D),
                accent: rgb(0xE78284),
                accent_secondary: rgb(0x8CAAEE),
                accent_tertiary: rgb(0xE5C890),
                shadow: rgb(0x181926),
            },
            Self::Macchiato => Palette {
                paper: rgb(0x24273A),
                sidebar: rgb(0x1E2030),
                ink: rgb(0xCAD3F5),
                muted: rgb(0xA5ADCB),
                divider: rgb(0x494D64),
                accent: rgb(0xED8796),
                accent_secondary: rgb(0x8AADF4),
                accent_tertiary: rgb(0xEED49F),
                shadow: rgb(0x11131C),
            },
            Self::Mocha => Palette {
                paper: rgb(0x1E1E2E),
                sidebar: rgb(0x181825),
                ink: rgb(0xCDD6F4),
                muted: rgb(0xA6ADC8),
                divider: rgb(0x45475A),
                accent: rgb(0xF38BA8),
                accent_secondary: rgb(0x89B4FA),
                accent_tertiary: rgb(0xF9E2AF),
                shadow: rgb(0x0B0B12),
            },
        }
    }
}

/// Syntax roles shared by LSP semantic tokens and the built-in fallback lexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodeRole {
    Text,
    Keyword,
    Function,
    Type,
    Variable,
    String,
    Number,
    Comment,
    Operator,
    Decorator,
}

/// Named code-block palettes. `Custom` means the user edited at least one color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CodeThemeKind {
    #[default]
    Paper,
    Ink,
    SolarizedLight,
    SolarizedDark,
    Custom,
}

impl CodeThemeKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Paper => "Paper",
            Self::Ink => "Ink",
            Self::SolarizedLight => "Solarized Light",
            Self::SolarizedDark => "Solarized Dark",
            Self::Custom => "Custom",
        }
    }

    pub(crate) fn presets() -> [Self; 4] {
        [
            Self::Paper,
            Self::Ink,
            Self::SolarizedLight,
            Self::SolarizedDark,
        ]
    }
}

/// Code-block colors, stored independently from the application [`Theme`].
/// Changing the app palette never rewrites these; the `更多 → 代码块` tab edits
/// them directly and persists the result in the session book.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct CodeTheme {
    pub(crate) kind: CodeThemeKind,
    pub(crate) background: Color32,
    pub(crate) border: Color32,
    pub(crate) selection: Color32,
    pub(crate) text: Color32,
    pub(crate) keyword: Color32,
    pub(crate) function: Color32,
    pub(crate) type_name: Color32,
    pub(crate) variable: Color32,
    pub(crate) string: Color32,
    pub(crate) number: Color32,
    pub(crate) comment: Color32,
    pub(crate) operator: Color32,
    pub(crate) decorator: Color32,
}

impl Default for CodeTheme {
    fn default() -> Self {
        Self::preset(CodeThemeKind::Paper)
    }
}

impl CodeTheme {
    pub(crate) fn preset(kind: CodeThemeKind) -> Self {
        let rgb = |hex: u32| {
            Color32::from_rgb(
                (hex >> 16) as u8,
                ((hex >> 8) & 0xff) as u8,
                (hex & 0xff) as u8,
            )
        };
        let (
            kind,
            background,
            border,
            selection,
            text,
            keyword,
            function,
            type_name,
            variable,
            string,
            number,
            comment,
            operator,
            decorator,
        ) = match kind {
            CodeThemeKind::Ink => (
                CodeThemeKind::Ink,
                0x15161A,
                0x34363D,
                0x2D4A6B,
                0xE6E6E6,
                0xFF7B72,
                0xD2A8FF,
                0xFFA657,
                0xE6E6E6,
                0xA5D6FF,
                0x79C0FF,
                0x8B949E,
                0x79C0FF,
                0xD2A8FF,
            ),
            CodeThemeKind::SolarizedLight => (
                CodeThemeKind::SolarizedLight,
                0xFDF6E3,
                0xD8CFB4,
                0xE8DFC8,
                0x657B83,
                0x859900,
                0x268BD2,
                0xB58900,
                0x657B83,
                0x2AA198,
                0xD33682,
                0x93A1A1,
                0xCB4B16,
                0x6C71C4,
            ),
            CodeThemeKind::SolarizedDark => (
                CodeThemeKind::SolarizedDark,
                0x002B36,
                0x0B4A57,
                0x0E4B5A,
                0x839496,
                0x859900,
                0x268BD2,
                0xB58900,
                0x839496,
                0x2AA198,
                0xD33682,
                0x586E75,
                0xCB4B16,
                0x6C71C4,
            ),
            CodeThemeKind::Paper | CodeThemeKind::Custom => (
                if kind == CodeThemeKind::Custom {
                    CodeThemeKind::Custom
                } else {
                    CodeThemeKind::Paper
                },
                0xF7F6F3,
                0xD8D4CB,
                0xD9E7F5,
                0x24292F,
                0xCF222E,
                0x8250DF,
                0x953800,
                0x24292F,
                0x0A3069,
                0x0550AE,
                0x6E7781,
                0x0550AE,
                0x8250DF,
            ),
        };
        Self {
            kind,
            background: rgb(background),
            border: rgb(border),
            selection: rgb(selection),
            text: rgb(text),
            keyword: rgb(keyword),
            function: rgb(function),
            type_name: rgb(type_name),
            variable: rgb(variable),
            string: rgb(string),
            number: rgb(number),
            comment: rgb(comment),
            operator: rgb(operator),
            decorator: rgb(decorator),
        }
    }

    pub(crate) fn color(&self, role: CodeRole) -> Color32 {
        match role {
            CodeRole::Text => self.text,
            CodeRole::Keyword => self.keyword,
            CodeRole::Function => self.function,
            CodeRole::Type => self.type_name,
            CodeRole::Variable => self.variable,
            CodeRole::String => self.string,
            CodeRole::Number => self.number,
            CodeRole::Comment => self.comment,
            CodeRole::Operator => self.operator,
            CodeRole::Decorator => self.decorator,
        }
    }
}

/// The paper / ink color roles shared by every widget and painter.
///
/// `paper` / `sidebar` / `ink` / `muted` / `divider` are the neutral grid every
/// surface is built from. The three `accent_*` roles are the Bauhaus primaries
/// (red, blue, yellow): they are used sparingly for geometric marks, active
/// rules and semantic colors, and never as body text color. `shadow` is the
/// solid color of the hard, unblurred offset shadows used by floating surfaces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Palette {
    pub(crate) paper: Color32,
    pub(crate) sidebar: Color32,
    pub(crate) ink: Color32,
    pub(crate) muted: Color32,
    pub(crate) divider: Color32,
    /// Primary accent (red): destructive text, geometric marks, active rules.
    pub(crate) accent: Color32,
    /// Secondary accent (blue): links and informational marks.
    pub(crate) accent_secondary: Color32,
    /// Tertiary accent (yellow): warnings and highlight marks.
    pub(crate) accent_tertiary: Color32,
    /// Solid fill of hard offset shadows; deliberately not translucent so the
    /// block reads as a printed shape instead of a soft glow.
    pub(crate) shadow: Color32,
}

impl Palette {
    pub(crate) fn new(dark: bool) -> Self {
        if dark {
            Self {
                paper: Color32::from_rgb(0x16, 0x16, 0x14),
                sidebar: Color32::from_rgb(0x22, 0x21, 0x1E),
                ink: Color32::from_rgb(0xF2, 0xEE, 0xE4),
                muted: Color32::from_rgb(0x9C, 0x97, 0x8C),
                divider: Color32::from_rgb(0x4A, 0x47, 0x41),
                accent: Color32::from_rgb(0xE0, 0x4B, 0x3E),
                accent_secondary: Color32::from_rgb(0x5B, 0x8D, 0xE0),
                accent_tertiary: Color32::from_rgb(0xE8, 0xB1, 0x0E),
                shadow: Color32::from_rgb(0x00, 0x00, 0x00),
            }
        } else {
            Self {
                paper: Color32::from_rgb(0xF4, 0xF1, 0xEA),
                sidebar: Color32::from_rgb(0xE7, 0xE2, 0xD8),
                ink: Color32::from_rgb(0x14, 0x14, 0x12),
                muted: Color32::from_rgb(0x7A, 0x76, 0x6E),
                divider: Color32::from_rgb(0xB9, 0xB3, 0xA7),
                accent: Color32::from_rgb(0xD4, 0x28, 0x28),
                accent_secondary: Color32::from_rgb(0x1D, 0x4E, 0x89),
                accent_tertiary: Color32::from_rgb(0xE8, 0xB1, 0x0E),
                shadow: Color32::from_rgb(0x14, 0x14, 0x12),
            }
        }
    }
}

/// Named type sizes before the user font scale is applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Typography {
    pub(crate) body: f32,
    pub(crate) heading: f32,
    pub(crate) small: f32,
    pub(crate) monospace: f32,
    pub(crate) sidebar_title: f32,
    pub(crate) composer: f32,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            body: 16.,
            heading: 21.,
            small: 12.,
            monospace: 14.,
            sidebar_title: 18.,
            composer: 18.,
        }
    }
}

/// Persisted UI font size in egui points. This is deliberately independent of
/// the window layout scale: resizing the window changes spacing and control
/// sizes, but never the reading size unless the user changes this setting.
pub(crate) const DEFAULT_UI_FONT_SIZE: f32 = 16.;
pub(crate) const MIN_UI_FONT_SIZE: f32 = 14.;
pub(crate) const MAX_UI_FONT_SIZE: f32 = 20.;

/// Converts the persisted point size into a multiplier over [`Typography::default`].
pub(crate) fn ui_font_scale(font_size: f32) -> f32 {
    font_size.clamp(MIN_UI_FONT_SIZE, MAX_UI_FONT_SIZE) / Typography::default().body
}

/// Writes the app type scale into an egui style. Sizes are absolute egui
/// points, so they stay fixed while the window layout scale changes.
pub(crate) fn text_styles(style: &mut egui::Style, font_scale: f32) {
    let text = Typography::default();
    for (text_style, size) in [
        (egui::TextStyle::Body, text.body),
        (egui::TextStyle::Button, text.body),
        (egui::TextStyle::Heading, text.heading),
        (egui::TextStyle::Small, text.small),
    ] {
        style
            .text_styles
            .insert(text_style, egui::FontId::proportional(size * font_scale));
    }
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::monospace(text.monospace * font_scale),
    );
}

/// Applies the persisted font size to both built-in themes. Called at startup
/// and whenever the user changes the setting, so scopes that do not call
/// `roomy_style` still inherit the configured size.
pub(crate) fn apply_ui_font_size(ctx: &egui::Context, font_size: f32) {
    let scale = ui_font_scale(font_size);
    ctx.all_styles_mut(|style| {
        text_styles(style, scale);
        quiet_debug_overlays(style);
    });
}

/// egui draws orange "Unaligned" guides over every non-pixel-aligned rect in
/// debug builds. They are a developer aid, not part of the interface, so the
/// app turns them off; they would otherwise cover the header and toolbars.
pub(crate) fn quiet_debug_overlays(style: &mut egui::Style) {
    #[cfg(debug_assertions)]
    {
        style.debug.show_unaligned = false;
    }
    #[cfg(not(debug_assertions))]
    let _ = style;
}

/// Derives the font multiplier from the style a scope inherited. `roomy_style`
/// uses this so the globally configured text size is preserved while spacing
/// still follows the window layout scale.
pub(crate) fn font_scale_from_style(style: &egui::Style) -> f32 {
    let body = style
        .text_styles
        .get(&egui::TextStyle::Body)
        .map_or(Typography::default().body, |font| font.size);
    (body / Typography::default().body).clamp(
        MIN_UI_FONT_SIZE / Typography::default().body,
        MAX_UI_FONT_SIZE / Typography::default().body,
    )
}

/// Base egui visuals used by tests and non-themed surfaces.
#[cfg(test)]
pub(crate) fn app_visuals(dark: bool) -> egui::Visuals {
    visuals_from(Palette::new(dark))
}

/// Visuals for a selected theme. The palette itself decides light or dark, so a
/// configured theme never silently follows the opposite mode.
pub(crate) fn app_visuals_for(kind: ThemeKind) -> egui::Visuals {
    visuals_from(kind.palette())
}

fn visuals_from(colors: Palette) -> egui::Visuals {
    let dark = colors.ink.r() > 128;
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);
    visuals.menu_corner_radius = egui::CornerRadius::same(5);
    visuals.window_corner_radius = egui::CornerRadius::same(5);
    visuals.window_stroke = Stroke::new(2., colors.ink);
    visuals.window_fill = colors.paper;
    // Hard offset blocks instead of blurred glows: floating surfaces read as
    // printed shapes laid on the paper.
    let hard_shadow = egui::epaint::Shadow {
        offset: [4, 4],
        blur: 0,
        spread: 0,
        color: colors.shadow,
    };
    visuals.popup_shadow = hard_shadow;
    visuals.window_shadow = hard_shadow;
    // Semantic colors come from the accent roles so warnings, links and
    // destructive actions share one palette with the geometric marks.
    visuals.error_fg_color = colors.accent;
    visuals.warn_fg_color = colors.accent_tertiary;
    visuals.hyperlink_color = colors.accent_secondary;
    visuals.selection.bg_fill =
        Color32::from_rgba_unmultiplied(colors.ink.r(), colors.ink.g(), colors.ink.b(), 72);
    visuals.selection.stroke = Stroke::new(2., colors.ink);
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.bg_fill = Color32::TRANSPARENT;
        widget.weak_bg_fill = Color32::TRANSPARENT;
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke = Stroke::new(2., colors.ink);
        widget.corner_radius = egui::CornerRadius::same(5);
    }
    visuals.widgets.hovered.bg_stroke = Stroke::new(2., colors.ink);
    visuals.widgets.hovered.expansion = 0.;
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn defaults_are_split_and_toggle_options_match_brightness() {
        assert!(!ThemeKind::DefaultLight.dark());
        assert!(ThemeKind::DefaultDark.dark());
        assert!(ThemeKind::all().contains(&ThemeKind::DefaultLight));
        assert!(ThemeKind::all().contains(&ThemeKind::DefaultDark));
        assert!(ThemeKind::light_options().iter().all(|kind| !kind.dark()));
        assert!(ThemeKind::dark_options().iter().all(|kind| kind.dark()));
        assert_eq!(
            ThemeKind::light_options(),
            [ThemeKind::DefaultLight, ThemeKind::Latte]
        );
        assert_eq!(
            ThemeKind::dark_options(),
            [
                ThemeKind::DefaultDark,
                ThemeKind::Frappe,
                ThemeKind::Macchiato,
                ThemeKind::Mocha
            ]
        );
        assert_ne!(
            ThemeKind::DefaultLight.palette(),
            ThemeKind::DefaultDark.palette()
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn selection_wash_is_translucent_and_visible_on_every_theme() {
        for kind in ThemeKind::all() {
            let visuals = app_visuals_for(kind);
            let paper = kind.palette().paper;
            let wash = visuals.selection.bg_fill;
            assert!(
                wash.a() > 0 && wash.a() < 255,
                "{kind:?} selection must be translucent so raster glyphs stay readable"
            );
            let alpha = wash.a() as f32 / 255.;
            let [wash_r, wash_g, wash_b, _] = wash.to_srgba_unmultiplied();
            let blended = |base: u8, tint: u8| base as f32 * (1. - alpha) + tint as f32 * alpha;
            let delta = (blended(paper.r(), wash_r) - paper.r() as f32)
                .abs()
                .max((blended(paper.g(), wash_g) - paper.g() as f32).abs())
                .max((blended(paper.b(), wash_b) - paper.b() as f32).abs());
            assert!(
                delta > 20.,
                "{kind:?} selection wash is too close to the paper: {delta}"
            );
        }
    }
}
