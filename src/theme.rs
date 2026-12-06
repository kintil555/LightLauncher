use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Rounding, Stroke, TextStyle};

pub const BG: Color32 = Color32::from_rgb(22, 24, 28); // Modrinth surface-1
pub const PANEL: Color32 = Color32::from_rgb(29, 31, 35);
pub const CARD: Color32 = Color32::from_rgb(39, 41, 46);
pub const CARD_HOVER: Color32 = Color32::from_rgb(52, 54, 60);
pub const ACCENT: Color32 = Color32::from_rgb(27, 217, 106); // Modrinth brand green
pub const ACCENT_DIM: Color32 = Color32::from_rgb(0, 175, 92);
pub const TEXT: Color32 = Color32::from_rgb(236, 240, 245);
pub const MUTED: Color32 = Color32::from_rgb(150, 162, 176);
pub const DANGER: Color32 = Color32::from_rgb(255, 73, 110);
pub const ON_ACCENT: Color32 = Color32::from_rgb(8, 24, 14);

pub const PALETTE: [Color32; 6] = [
    Color32::from_rgb(120, 190, 255),
    Color32::from_rgb(150, 220, 200),
    Color32::from_rgb(190, 170, 255),
    Color32::from_rgb(255, 190, 150),
    Color32::from_rgb(255, 170, 190),
    Color32::from_rgb(200, 225, 140),
];

/// Hardcoded app font (Minecraft Five (FontStruct)), embedded in the binary. Swap the file to change it.
const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/MinecraftFive.otf");

fn load_font(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("app".into(), FontData::from_static(FONT_BYTES).tweak(egui::FontTweak { scale: 0.78, ..Default::default() }));
    // Front of the list; egui's built-in fonts stay behind it as fallback for symbols/emoji.
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        if let Some(list) = fonts.families.get_mut(&fam) {
            list.insert(0, "app".into());
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    load_font(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(14, 15, 18);
    v.window_rounding = Rounding::same(16.0);
    v.window_stroke = Stroke::new(1.0, CARD_HOVER);
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.hyperlink_color = ACCENT;
    let r = Rounding::same(12.0);
    v.widgets.noninteractive.rounding = r;
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.rounding = r;
    v.widgets.active.rounding = r;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE); // also drives RichText::strong()
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.hovered.bg_fill = CARD_HOVER;
    v.widgets.hovered.weak_bg_fill = CARD_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_DIM);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, CARD_HOVER);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, CARD_HOVER);
    v.widgets.active.bg_fill = ACCENT;
    v.widgets.active.weak_bg_fill = ACCENT;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 12.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.button_padding = egui::vec2(11.0, 5.0);
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(26.0));
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.0));
    });
}
