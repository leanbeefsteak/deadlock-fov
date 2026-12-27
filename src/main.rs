#![windows_subsystem = "windows"] // no console window behind the app

mod config;
mod look;
mod win32;

use config::Files;
use eframe::egui;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TITLE: &str = "Deadlock FOV";
const GAME: &str = "deadlock.exe";
const SAVE_DELAY: Duration = Duration::from_millis(300);
/// What can be typed. The slider covers the useful part of it.
const DEGREES: RangeInclusive<f64> = 60.0..=150.0;
const RATIO: RangeInclusive<f64> = 1.0..=7.0;

fn main() -> eframe::Result {
    if !win32::is_only_copy(TITLE) {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([480.0, 316.0])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(look::icon()),
        ..Default::default()
    };
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(|creation| {
            look::apply(&creation.egui_ctx);
            Ok(Box::new(App::new(std::env::args_os().nth(1).map(PathBuf::from))))
        }),
    );
    if let Err(error) = &result {
        win32::show_error(
            TITLE,
            &format!("Deadlock FOV couldn't open its window.\n\n{error}\n\nUpdating your graphics driver may help."),
        );
    }
    result
}

struct App {
    /// None when startup failed: the controls are hidden so they can't overwrite the remembered value.
    files: Option<Files>,
    value: Option<f64>,
    unsaved_since: Option<Instant>,
    status: String,
    /// The status is something that went wrong.
    problem: bool,
}

impl App {
    /// Uses the given gameinfo.gi, or finds it through Steam.
    fn new(config: Option<PathBuf>) -> Self {
        let chosen = config.is_some();
        match Files::find(config).and_then(|files| files.load().map(|loaded| (files, loaded))) {
            Ok((files, loaded)) => {
                if chosen {
                    files.remember_location();
                }
                let status = match loaded.value {
                    Some(_) if loaded.restored => &written("An update had removed your FOV. It's back."),
                    Some(_) => "Loaded from your game config.",
                    None => "No custom FOV set. Move the slider or type a number.",
                };
                Self {
                    files: Some(files),
                    value: loaded.value,
                    unsaved_since: None,
                    status: with_warning(status, loaded.remembered),
                    problem: !loaded.remembered,
                }
            }
            Err(error) => Self {
                files: None,
                value: None,
                unsaved_since: None,
                status: error,
                problem: true,
            },
        }
    }

    fn save(&mut self) -> bool {
        self.unsaved_since = None;
        let (Some(files), Some(value)) = (&self.files, self.value) else {
            return true;
        };
        let result = files.save(value);
        self.status = match &result {
            Ok(remembered) => with_warning(&written("Saved."), *remembered),
            Err(error) => format!("Not saved. {error}"),
        };
        self.problem = result != Ok(true);
        result.is_ok()
    }

    /// Saves shortly after the last change, or at once when the window is closing.
    fn autosave(&mut self, ctx: &egui::Context) {
        let Some(since) = self.unsaved_since else { return };
        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.save() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose); // stay open once so the error is seen
            }
        } else if since.elapsed() >= SAVE_DELAY {
            self.save();
        } else {
            ctx.request_repaint_after(SAVE_DELAY - since.elapsed());
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        let monitor = ui.input(|i| i.viewport().monitor_size).filter(|size| size.x > size.y);
        let normal = monitor.map_or(16.0 / 9.0, |size| f64::from(size.x / size.y));
        let normal = (normal * 100.0).round() / 100.0;
        let mut value = self.value.unwrap_or(normal);

        let panel = egui::Frame::central_panel(ui.style()).inner_margin(20.0);
        egui::CentralPanel::default().frame(panel).show(ui, |ui| {
            if self.files.is_none() {
                self.show_startup_problem(ui);
                return;
            }
            let before = value;
            let fov_label = ui.horizontal_top(|ui| {
                let numbers = ui.vertical(|ui| {
                    ui.set_width(170.0);
                    let fov_label = ui.colored_label(look::MUTED, "Field of view");
                    // Rounded to what is shown, so clicking in and out without typing changes nothing.
                    let mut degrees = to_degrees(value).round();
                    if number_box(ui, &mut degrees, DEGREES, 0, "°", 44.0)
                        .labelled_by(fov_label.id)
                        .changed()
                    {
                        value = from_degrees(degrees.clamp(*DEGREES.start(), *DEGREES.end()));
                    }
                    ui.add_space(10.0);
                    let label = ui.colored_label(look::MUTED, "Config value");
                    let mut ratio = round_to(value, 2);
                    if number_box(ui, &mut ratio, RATIO, 2, "", 22.0)
                        .labelled_by(label.id)
                        .changed()
                    {
                        value = ratio.clamp(*RATIO.start(), *RATIO.end());
                    }
                    fov_label.id
                });
                let size = egui::vec2(ui.available_width(), 150.0);
                look::view_wedge(ui, to_degrees(value), to_degrees(normal), size);
                numbers.inner
            });
            ui.add_space(12.0);

            ui.spacing_mut().slider_width = ui.available_width();
            let slider = egui::Slider::new(&mut value, normal..=normal * 1.7)
                .step_by(0.01)
                .show_value(false)
                .clamping(egui::SliderClamping::Edits); // a typed value outside the range stays as it is
            ui.add(slider).labelled_by(fov_label.inner);
            if value != before {
                self.value = Some(value);
                self.unsaved_since = Some(Instant::now());
            }
            ui.add_space(8.0);
            self.show_status(ui);
            ui.add_space(4.0);
            let help = "Click a number to type it. Dashed lines show the normal view. \
                        Degrees are an estimate, with the in-game Camera FOV at 90.";
            ui.label(egui::RichText::new(help).small().color(look::MUTED));
        });
        self.autosave(ui.ctx()); // again here, so a change made in the closing frame isn't lost
    }

    fn show_startup_problem(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Can't reach the game's config").size(20.0));
        ui.add_space(8.0);
        self.show_status(ui);
        ui.add_space(8.0);
        ui.label("Close and reopen this app to try again, or choose the file yourself. It's called gameinfo.gi, in Deadlock\\game\\citadel.");
        ui.add_space(12.0);
        let button = ui.add(look::main_button("Choose file"));
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("You can also drag the file onto this window.")
                .small()
                .color(look::MUTED),
        );

        let dropped = ui.input(|i| i.raw.dropped_files.first().map(|file| file.path().to_path_buf()));
        let choose = || win32::choose_file("Choose Deadlock's gameinfo.gi", "gameinfo.gi");
        let file = dropped.or_else(|| button.clicked().then(choose).flatten());
        if file.is_some() {
            *self = Self::new(file);
        }
    }

    fn show_status(&self, ui: &mut egui::Ui) {
        let text = egui::RichText::new(&self.status);
        ui.label(if self.problem { text.color(look::PROBLEM) } else { text });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.autosave(ctx); // runs even while minimised
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
}

/// Deadlock only reads its config when it starts, so say so if it's open now.
fn written(status: &str) -> String {
    if win32::is_running(GAME) {
        return format!("{status} Deadlock is open, so restart it to see the change.");
    }
    status.into()
}

fn with_warning(status: &str, remembered: bool) -> String {
    if remembered {
        return status.into();
    }
    format!("{status}\nIt couldn't be remembered, so the next game update will remove it.")
}

/// A number you can click to type into, or drag.
fn number_box(
    ui: &mut egui::Ui,
    value: &mut f64,
    range: RangeInclusive<f64>,
    decimals: usize,
    suffix: &str,
    size: f32,
) -> egui::Response {
    let hint = format!("Click to type, {} to {}", range.start(), range.end());
    let number = egui::DragValue::new(value)
        .range(range.clone())
        .clamp_existing_to_range(false)
        .speed(0.1_f64.powi(decimals as i32))
        .fixed_decimals(decimals)
        .suffix(egui::RichText::new(suffix).font(look::number_font(size)))
        .min_size(egui::vec2(size * 2.8, size * 1.3))
        .custom_parser(move |text| parse_typed(text, &range, decimals));
    ui.scope(|ui| {
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Heading, look::number_font(size));
        ui.style_mut().drag_value_text_style = egui::TextStyle::Heading;
        ui.add(number).on_hover_text(hint)
    })
    .inner
}

/// None for anything outside the range, so half-typed numbers (the "1" of "110") are never saved.
fn parse_typed(text: &str, range: &RangeInclusive<f64>, decimals: usize) -> Option<f64> {
    let value = round_to(text.trim().replace(',', ".").parse().ok()?, decimals);
    range.contains(&value).then_some(value)
}

fn round_to(value: f64, decimals: usize) -> f64 {
    let scale = 10_f64.powi(decimals as i32);
    (value * scale).round() / scale
}

// The game's 90 is taken as the width on a 16:9 screen; a wider ratio adds to the sides.
fn to_degrees(ratio: f64) -> f64 {
    (ratio * 9.0 / 16.0).atan().to_degrees() * 2.0
}

fn from_degrees(degrees: f64) -> f64 {
    (degrees / 2.0).to_radians().tan() * 16.0 / 9.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
    use egui::{Event, RawInput, ViewportCommand, ViewportEvent, ViewportId};

    /// Runs one frame the way eframe does: `logic` first, then `ui`.
    fn frame(app: &mut App, ctx: &egui::Context, input: RawInput) -> egui::FullOutput {
        ctx.run_ui(input, |ui| {
            app.autosave(ui.ctx());
            app.show(ui);
        })
    }

    #[test]
    fn a_change_in_the_closing_frame_is_saved() {
        let files = config::tests::files("closing");
        let config = files.config.clone();
        let mut app = App {
            files: Some(files),
            value: None,
            unsaved_since: None,
            status: String::new(),
            problem: false,
        };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let tree = frame(&mut app, &ctx, RawInput::default())
            .platform_output
            .accesskit_update
            .unwrap();
        let slider = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Slider)
            .unwrap()
            .0;

        let closing_with = |value| {
            let mut input = RawInput::default();
            input.events.push(Event::AccessKitActionRequest(ActionRequest {
                action: Action::SetValue,
                target_tree: TreeId::ROOT,
                target_node: slider,
                data: Some(ActionData::NumericValue(value)),
            }));
            input
                .viewports
                .entry(ViewportId::ROOT)
                .or_default()
                .events
                .push(ViewportEvent::Close);
            input
        };
        let stays_open = |output: egui::FullOutput| {
            output.viewport_output[&ViewportId::ROOT]
                .commands
                .contains(&ViewportCommand::CancelClose)
        };

        assert!(!stays_open(frame(&mut app, &ctx, closing_with(2.4))));
        assert!(
            std::fs::read_to_string(&config)
                .unwrap()
                .contains("\"r_aspectratio\" \"2.40\"")
        );

        std::fs::remove_file(&config).unwrap(); // the save fails, so the window must stay open to say so
        assert!(stays_open(frame(&mut app, &ctx, closing_with(2.5))));
        assert!(app.status.starts_with("Not saved."), "{}", app.status);
        std::fs::remove_dir_all(config.parent().unwrap()).unwrap();
    }

    #[test]
    fn typed_degrees_come_back_the_same_after_saving() {
        for degrees in 60..=150 {
            let saved = round_to(from_degrees(degrees.into()), 2);
            assert_eq!(to_degrees(saved).round(), degrees.into());
            assert!(RATIO.contains(&saved));
        }
        assert_eq!(round_to(from_degrees(90.0), 2), 1.78);
    }

    #[test]
    fn ignores_half_typed_and_out_of_range_numbers() {
        for text in ["", "1", "11", "300", "-90", "abc", "NaN", "inf"] {
            assert_eq!(parse_typed(text, &DEGREES, 0), None, "{text}");
        }
        assert_eq!(parse_typed(" 110 ", &DEGREES, 0), Some(110.0));
        assert_eq!(parse_typed("2,157", &RATIO, 2), Some(2.16));
        assert_eq!(parse_typed("0", &RATIO, 2), None);
    }
}
