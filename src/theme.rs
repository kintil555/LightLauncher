use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Rounding, Stroke, TextStyle};

pub const BG: Color32 = Color32::from_rgb(13, 17, 23);
pub const PANEL: Color32 = Color32::from_rgb(20, 26, 34);
pub const CARD: Color32 = Color32::from_rgb(27, 35, 46);
pub const CARD_HOVER: Color32 = Color32::from_rgb(36, 47, 62);
pub const ACCENT: Color32 = Color32::from_rgb(190, 225, 255); // white-blue
pub const ACCENT_DIM: Color32 = Color32::from_rgb(108, 160, 210);
pub const TEXT: Color32 = Color32::from_rgb(232, 240, 250);
pub const MUTED: Color32 = Color32::from_rgb(138, 154, 173);
pub const DANGER: Color32 = Color32::from_rgb(255, 105, 125);
pub const ON_ACCENT: Color32 = Color32::from_rgb(10, 22, 36);

pub const PALETTE: [Color32; 6] = [
    Color32::from_rgb(120, 190, 255),
    Color32::from_rgb(150, 220, 200),
    Color32::from_rgb(190, 170, 255),
    Color32::from_rgb(255, 190, 150),
    Color32::from_rgb(255, 170, 190),
    Color32::from_rgb(200, 225, 140),
];

/// Loads the first .ttf/.otf found in `assets/fonts` (cwd or next to the exe).
/// Put "Minecraft Five" (FontStruct #2655924) there.
fn load_font(ctx: &egui::Context) {
    let mut dirs = vec![std::path::PathBuf::from("assets/fonts")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("assets/fonts"));
        }
    }
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
            if ext != "ttf" && ext != "otf" {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&p) {
                let mut fonts = FontDefinitions::default();
                fonts.font_data.insert("mc".into(), FontData::from_owned(bytes));
                for fam in [FontFamily::Proportional, FontFamily::Monospace] {
                    if let Some(list) = fonts.families.get_mut(&fam) {
                        list.insert(0, "mc".into());
                    }
                }
                ctx.set_fonts(fonts);
                return;
            }
        }
    }
}

pub fn apply(ctx: &egui::Context) {
    load_font(ctx);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(10, 13, 18);
    v.window_rounding = Rounding::same(14.0);
    v.window_stroke = Stroke::new(1.0, CARD_HOVER);
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.hyperlink_color = ACCENT;
    let r = Rounding::same(10.0);
    v.widgets.noninteractive.rounding = r;
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.rounding = r;
    v.widgets.active.rounding = r;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.active.fg_stroke = Stroke::new(1.0, ON_ACCENT);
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
        s.spacing.item_spacing = egui::vec2(10.0, 10.0);
        s.spacing.interact_size.y = 34.0;
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.button_padding = egui::vec2(14.0, 8.0);
        s.text_styles.insert(TextStyle::Heading, FontId::proportional(28.0));
        s.text_styles.insert(TextStyle::Body, FontId::proportional(16.0));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(16.0));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(13.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(14.0));
    });
}
