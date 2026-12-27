//! Colours, fonts and the picture of the view.
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Stroke, TextStyle, Vec2, vec2,
};
use std::sync::Arc;

const DEEP: Color32 = Color32::from_rgb(0x14, 0x28, 0x2B);
const RAISED: Color32 = Color32::from_rgb(0x1F, 0x3A, 0x3D);
const RAIL: Color32 = Color32::from_rgb(0x35, 0x58, 0x5B);
const LAMP: Color32 = Color32::from_rgb(0xE9, 0xB9, 0x5B);
const PAPER: Color32 = Color32::from_rgb(0xF1, 0xEA, 0xD8);
pub const MUTED: Color32 = Color32::from_rgb(0xA3, 0xB8, 0xB5);
pub const PROBLEM: Color32 = Color32::from_rgb(0xF2, 0x97, 0x7C);

/// The font for the two big numbers.
pub fn number_font(size: f32) -> FontId {
    FontId::monospace(size)
}

/// For the one thing to do on a screen.
pub fn main_button(text: &str) -> egui::Button<'_> {
    let text = egui::RichText::new(text).color(DEEP);
    egui::Button::new(text).fill(LAMP).min_size(vec2(0.0, 32.0))
}

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Dark);
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark)); // dark title bar
    ctx.all_styles_mut(|style| {
        style.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        style.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        style.interaction.selectable_labels = false;
        style.spacing.slider_rail_height = 6.0;

        let visuals = &mut style.visuals;
        visuals.panel_fill = DEEP;
        visuals.override_text_color = Some(PAPER);
        visuals.text_edit_bg_color = Some(RAISED);
        visuals.slider_trailing_fill = true;
        visuals.handle_shape = egui::style::HandleShape::Circle;
        visuals.selection.bg_fill = LAMP;
        visuals.selection.stroke = Stroke::new(1.0, DEEP);

        let widgets = &mut visuals.widgets;
        for (widget, fill, border) in [
            (&mut widgets.inactive, RAIL, RAISED),
            (&mut widgets.hovered, LAMP, LAMP),
            (&mut widgets.active, LAMP, LAMP),
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = RAISED;
            widget.bg_stroke = Stroke::new(1.0, border);
            widget.fg_stroke = Stroke::new(2.0, LAMP);
            widget.corner_radius = 4.into();
            widget.expansion = 0.0;
        }
    });
}

/// Fonts that come with Windows. If one is missing, the library's own is used.
fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let centred = FontTweak {
        y_offset_factor: 0.07, // its digits sit high in the line
        ..Default::default()
    };
    let folder = std::env::var_os("WINDIR").unwrap_or_default();
    for (file, family, tweak) in [
        ("segoeui.ttf", FontFamily::Proportional, FontTweak::default()),
        ("bahnschrift.ttf", FontFamily::Monospace, centred),
    ] {
        if let Ok(data) = std::fs::read(std::path::Path::new(&folder).join("Fonts").join(file)) {
            fonts
                .font_data
                .insert(file.into(), Arc::new(FontData::from_owned(data).tweak(tweak)));
            fonts.families.entry(family).or_default().insert(0, file.into());
        }
    }
    fonts
}

/// What the player sees, from above: a lit wedge as wide as the FOV, with dashed lines at the normal width.
pub fn view_wedge(ui: &mut egui::Ui, degrees: f64, normal_degrees: f64, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let eye = rect.center_bottom() - vec2(0.0, 6.0);
    let reach = rect.height() - 10.0;
    let at = |degrees: f64| {
        let (sin, cos) = (degrees as f32).to_radians().sin_cos();
        eye + reach * vec2(sin, -cos)
    };

    const STEPS: u32 = 64;
    let mut light = egui::Mesh::default();
    light.colored_vertex(eye, LAMP.gamma_multiply(0.85));
    for step in 0..=STEPS {
        let along = f64::from(step) / f64::from(STEPS) - 0.5;
        light.colored_vertex(at(degrees * along), LAMP.gamma_multiply(0.05));
        if step > 0 {
            light.add_triangle(0, step, step + 1);
        }
    }
    let painter = ui.painter();
    painter.add(light);
    for side in [-0.5, 0.5] {
        painter.line_segment([eye, at(degrees * side)], Stroke::new(1.5, LAMP));
        let normal = [eye, at(normal_degrees * side)];
        painter.extend(egui::Shape::dashed_line(&normal, Stroke::new(1.0, MUTED), 4.0, 4.0));
    }
    painter.circle_filled(eye, 4.0, PAPER);
}

/// The same wedge as a small picture for the title bar and taskbar.
pub fn icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let mut rgba = Vec::new();
    for y in 0..SIZE {
        for x in 0..SIZE {
            let from_eye = vec2(x as f32 - 31.5, 50.5 - y as f32);
            let lit = from_eye.y > 0.0 && from_eye.length() < 37.0 && from_eye.x.abs() < from_eye.y * 1.1;
            rgba.extend(if lit { LAMP } else { DEEP }.to_array());
        }
    }
    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_not_cut_off() {
        let icon = icon();
        let size = icon.width as usize;
        let lit = |x: usize, y: usize| icon.rgba[(y * size + x) * 4..][..4] == LAMP.to_array();
        assert!(lit(size / 2, size / 2));
        assert!((0..size).all(|i| !lit(i, 0) && !lit(i, size - 1) && !lit(0, i) && !lit(size - 1, i)));
    }
}
