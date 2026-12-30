//! Colour themes shared by every view.

use eframe::egui::{self, Color32};

pub const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub name: &'static str,
    pub bg: Color32,
    pub bg_alt: Color32,
    pub card: Color32,
    pub card_alt: Color32,
    pub inset: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub border: Color32,
    pub border_alpha: f32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub on_accent: Color32,
    pub good: Color32,
    pub bad: Color32,
    pub warn: Color32,
    pub tone: Color32,
    pub band_low: Color32,
    pub band_neutral: Color32,
    pub band_high: Color32,
    pub band_custom: Color32,
    pub spectrum_a: Color32,
    pub spectrum_b: Color32,
    pub spectrum_c: Color32,
    pub glow: f32,
    pub shadow: f32,
    pub light: bool,
}

impl Theme {
    pub fn band(&self, i: usize) -> Color32 {
        [self.band_low, self.band_neutral, self.band_high, self.band_custom][i.min(3)]
    }
    pub fn line(&self, k: f32) -> Color32 {
        alpha(self.border, self.border_alpha * k)
    }
    pub fn track(&self) -> Color32 {
        if self.light { self.control_hover } else { self.inset }
    }
    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = if self.light { egui::Visuals::light() } else { egui::Visuals::dark() };
        v.panel_fill = self.bg;
        v.window_fill = self.card;
        v.extreme_bg_color = self.inset;
        v.faint_bg_color = self.card_alt;
        v.override_text_color = Some(self.text);
        v.window_stroke = egui::Stroke::new(1.0_f32, self.line(2.0));
        v.selection.bg_fill = alpha(self.accent, 0.35);
        v.selection.stroke = egui::Stroke::new(1.0_f32, self.accent);
        v.hyperlink_color = self.accent;
        v.slider_trailing_fill = true;
        v.window_shadow.color = alpha(Color32::BLACK, self.shadow);
        v.popup_shadow.color = alpha(Color32::BLACK, self.shadow);
        let r = egui::CornerRadius::same(7);
        for (w, fill) in [
            (&mut v.widgets.noninteractive, self.card),
            (&mut v.widgets.inactive, self.control),
            (&mut v.widgets.hovered, self.control_hover),
            (&mut v.widgets.active, self.control_hover),
            (&mut v.widgets.open, self.control_hover),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = egui::Stroke::new(1.0_f32, self.line(1.5));
            w.fg_stroke = egui::Stroke::new(1.0_f32, self.text);
            w.corner_radius = r;
            w.expansion = 0.0;
        }
        v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, alpha(self.accent, 0.6));
        v.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, self.accent);
        v.widgets.inactive.bg_fill = self.control_hover;
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.interact_size.y = 24.0;
            s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
            s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
            s.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.0));
            s.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(11.0));
        });
    }
}

/// Let each font family fall back to the others so symbols like arrows render everywhere.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let all: Vec<String> = fonts.font_data.keys().cloned().collect();
    for family in fonts.families.values_mut() {
        for name in &all {
            if !family.contains(name) {
                family.push(name.clone());
            }
        }
    }
    let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    for (name, data) in [
        ("show", &include_bytes!("../assets/fonts/Shrikhand-Regular.ttf")[..]),
        ("body", &include_bytes!("../assets/fonts/AtkinsonHyperlegible-Regular.ttf")[..]),
        ("bold", &include_bytes!("../assets/fonts/AtkinsonHyperlegible-Bold.ttf")[..]),
    ] {
        fonts.font_data.insert(name.into(), egui::FontData::from_static(data).into());
        let list = std::iter::once(name.to_string()).chain(fallback.iter().cloned()).collect();
        fonts.families.insert(egui::FontFamily::Name(name.into()), list);
    }
    ctx.set_fonts(fonts);
}

pub static THEMES: [Theme; 5] = [
    Theme {
        name: "Midnight Studio",
        bg: hex(0x0D0F14),
        bg_alt: hex(0x11141C),
        card: hex(0x161922),
        card_alt: hex(0x1B1F2B),
        inset: hex(0x0F1218),
        control: hex(0x202533),
        control_hover: hex(0x2A3042),
        border: hex(0xFFFFFF),
        border_alpha: 0.08,
        text: hex(0xECEFF6),
        muted: hex(0x8C94A8),
        faint: hex(0x565E72),
        accent: hex(0x22D3EE),
        accent2: hex(0x8B5CF6),
        on_accent: hex(0x06121A),
        good: hex(0x34E0B0),
        bad: hex(0xFF5C7A),
        warn: hex(0xFBBF4D),
        tone: hex(0xC4A1FF),
        band_low: hex(0x38BDF8),
        band_neutral: hex(0xA78BFA),
        band_high: hex(0xF472B6),
        band_custom: hex(0x22D3EE),
        spectrum_a: hex(0x8B5CF6),
        spectrum_b: hex(0x22D3EE),
        spectrum_c: hex(0xA5F3FC),
        glow: 0.8,
        shadow: 0.45,
        light: false,
    },
    Theme {
        name: "Cyberpunk Neon",
        bg: hex(0x08080C),
        bg_alt: hex(0x0D0A16),
        card: hex(0x100E1A),
        card_alt: hex(0x171226),
        inset: hex(0x07060C),
        control: hex(0x1C1530),
        control_hover: hex(0x2A1E46),
        border: hex(0xFF2BD6),
        border_alpha: 0.22,
        text: hex(0xF4F0FF),
        muted: hex(0x9C8FC0),
        faint: hex(0x5E5280),
        accent: hex(0xFF2BD6),
        accent2: hex(0x2F7BFF),
        on_accent: hex(0x0A0010),
        good: hex(0x2BFFC6),
        bad: hex(0xFF3D6E),
        warn: hex(0xFFE14D),
        tone: hex(0x3D9BFF),
        band_low: hex(0x2F7BFF),
        band_neutral: hex(0xB44DFF),
        band_high: hex(0xFF2BD6),
        band_custom: hex(0x2BFFC6),
        spectrum_a: hex(0x2F7BFF),
        spectrum_b: hex(0xFF2BD6),
        spectrum_c: hex(0x2BFFC6),
        glow: 1.35,
        shadow: 0.6,
        light: false,
    },
    Theme {
        name: "Warm Analog",
        bg: hex(0x17110D),
        bg_alt: hex(0x1D1611),
        card: hex(0x241B15),
        card_alt: hex(0x2C211A),
        inset: hex(0x140F0B),
        control: hex(0x34281F),
        control_hover: hex(0x423327),
        border: hex(0xFFD9A0),
        border_alpha: 0.11,
        text: hex(0xF3E6D3),
        muted: hex(0xB09A82),
        faint: hex(0x75624F),
        accent: hex(0xF2A93B),
        accent2: hex(0xE0C068),
        on_accent: hex(0x1F1306),
        good: hex(0xE8C15A),
        bad: hex(0xE0603F),
        warn: hex(0xF59E42),
        tone: hex(0xF5E0B5),
        band_low: hex(0xC98A4B),
        band_neutral: hex(0xE0B04F),
        band_high: hex(0xD9744A),
        band_custom: hex(0xF2A93B),
        spectrum_a: hex(0xA8541F),
        spectrum_b: hex(0xF2A93B),
        spectrum_c: hex(0xFFE3A3),
        glow: 0.7,
        shadow: 0.5,
        light: false,
    },
    Theme {
        name: "Forest Moss",
        bg: hex(0x0E1411),
        bg_alt: hex(0x121A16),
        card: hex(0x17201B),
        card_alt: hex(0x1D2822),
        inset: hex(0x0B100D),
        control: hex(0x24312A),
        control_hover: hex(0x2E3E35),
        border: hex(0xD8E8D0),
        border_alpha: 0.1,
        text: hex(0xF1EEE2),
        muted: hex(0xA3B5A0),
        faint: hex(0x6E8270),
        accent: hex(0x34C77B),
        accent2: hex(0x8FBF5A),
        on_accent: hex(0x07140C),
        good: hex(0x4ADE80),
        bad: hex(0xE07A5F),
        warn: hex(0xF2B544),
        tone: hex(0xE9C46A),
        band_low: hex(0x5FA8A0),
        band_neutral: hex(0x8FBF5A),
        band_high: hex(0xE0A458),
        band_custom: hex(0x34C77B),
        spectrum_a: hex(0x2F6F55),
        spectrum_b: hex(0x34C77B),
        spectrum_c: hex(0xE3D27A),
        glow: 0.7,
        shadow: 0.5,
        light: false,
    },
    Theme {
        name: "Clean Light",
        bg: hex(0xF5F7FA),
        bg_alt: hex(0xEEF1F6),
        card: hex(0xFFFFFF),
        card_alt: hex(0xFAFBFD),
        inset: hex(0xF1F4F8),
        control: hex(0xEDF0F5),
        control_hover: hex(0xE2E7EF),
        border: hex(0x1B2340),
        border_alpha: 0.1,
        text: hex(0x161B2E),
        muted: hex(0x5F6880),
        faint: hex(0xA0A8BA),
        accent: hex(0x4338CA),
        accent2: hex(0x0D9488),
        on_accent: hex(0xFFFFFF),
        good: hex(0x0D9488),
        bad: hex(0xE11D48),
        warn: hex(0xD97706),
        tone: hex(0x7C3AED),
        band_low: hex(0x2563EB),
        band_neutral: hex(0x6D28D9),
        band_high: hex(0xDB2777),
        band_custom: hex(0x0D9488),
        spectrum_a: hex(0x4338CA),
        spectrum_b: hex(0x0D9488),
        spectrum_c: hex(0x14B8A6),
        glow: 0.35,
        shadow: 0.1,
        light: true,
    },
];

pub fn index_of(name: &str) -> Option<usize> {
    THEMES.iter().position(|t| t.name == name)
}
