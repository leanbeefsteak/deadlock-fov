#![windows_subsystem = "windows"] // no console window behind the app

mod config;
mod look;
mod win32;

use config::{Files, Loaded};
use eframe::egui;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const TITLE: &str = "Deadlock FOV";
const GAME: &str = "deadlock.exe";
const SAVE_DELAY: Duration = Duration::from_millis(300);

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
        let opened = Files::find(config).and_then(|files| files.load().map(|loaded| (files, loaded)));
        if chosen && let Ok((files, _)) = &opened {
            files.remember_location();
        }
        Self::showing(opened)
    }

    fn showing(opened: Result<(Files, Loaded), String>) -> Self {
        match opened {
            Ok((files, loaded)) => {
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

    /// Opening the app again only brings this window forward, so look then whether an update wiped the value.
    fn refresh(&mut self, ctx: &egui::Context) {
        let came_forward = ctx.input(|i| i.events.contains(&egui::Event::WindowFocused(true)));
        if !came_forward || self.unsaved_since.is_some() {
            return; // an unsaved change goes first
        }
        let Some(files) = self.files.take() else { return };
        let loaded = files.load();
        let shown = |value: Option<f64>| value.map(|value| round_to(value, 2));
        let same = matches!(&loaded, Ok(now) if !now.restored && shown(now.value) == shown(self.value));
        match (same, self.problem) {
            (true, false) => self.files = Some(files), // nothing new, so the status stays too
            (false, true) => {
                self.files = Some(files);
                self.save(); // the last change never reached the file, so try again
            }
            _ => *self = Self::showing(loaded.map(|loaded| (files, loaded))),
        }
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

    /// `screen` is the width of the game's screen divided by its height.
    fn show(&mut self, ui: &mut egui::Ui, screen: f64) {
        let normal = round_to(screen, 2);
        let widest = round_to(normal * 1.6875, 2); // 3.00 on a 16:9 screen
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
                    let limits = to_degrees(normal).round()..=to_degrees(widest).round();
                    if number_box(ui, &mut degrees, limits, 0, "°", 44.0)
                        .labelled_by(fov_label.id)
                        .changed()
                    {
                        value = from_degrees(degrees).clamp(normal, widest);
                    }
                    ui.add_space(10.0);
                    let label = ui.colored_label(look::MUTED, "Config value");
                    let mut ratio = round_to(value, 2);
                    if number_box(ui, &mut ratio, normal..=widest, 2, "", 22.0)
                        .labelled_by(label.id)
                        .changed()
                    {
                        value = ratio.clamp(normal, widest);
                    }
                    fov_label.id
                });
                let size = egui::vec2(ui.available_width(), 150.0);
                look::view_wedge(ui, to_degrees(value), to_degrees(normal), size);
                numbers.inner
            });
            ui.add_space(12.0);

            ui.spacing_mut().slider_width = ui.available_width();
            let slider = egui::Slider::new(&mut value, normal..=widest)
                .step_by(0.01)
                .show_value(false)
                .clamping(egui::SliderClamping::Edits); // a wider value already in the file stays as it is
            ui.add(slider).labelled_by(fov_label.inner);
            if value != before {
                self.value = Some(value);
                self.unsaved_since = Some(Instant::now());
                ui.ctx().request_discard("a number was drawn before the change"); // so they always match
            }
            ui.add_space(8.0);
            self.show_status(ui);
            ui.add_space(4.0);
            let help = format!(
                "Click a number to type it, up to {:.0}° or {widest:.2}. Dashed lines show the normal view. \
                 Degrees are an estimate, with the in-game Camera FOV at 90.",
                to_degrees(widest)
            );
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
        self.refresh(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        // The game fills the main screen, whichever screen this window is on.
        self.show(ui, win32::main_screen_ratio().unwrap_or(16.0 / 9.0));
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
        let mut output = ctx.run_ui(input, |ui| {
            app.autosave(ui.ctx());
            app.refresh(ui.ctx());
            app.show(ui, 16.0 / 9.0);
        });
        output.textures_delta.clear(); // nothing is drawn here, and egui checks that this isn't forgotten
        output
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
    fn coming_back_to_the_window_restores_a_wiped_value() {
        let files = config::tests::files("wiped");
        let config = files.config.clone();
        let stock = std::fs::read_to_string(&config).unwrap();
        let mut app = App {
            files: Some(files),
            value: Some(2.518), // saved as 2.52
            unsaved_since: None,
            status: String::new(),
            problem: false,
        };
        assert!(app.save());
        let ctx = egui::Context::default();
        let come_back = |app: &mut App| {
            let events = vec![Event::WindowFocused(true)];
            frame(
                app,
                &ctx,
                RawInput {
                    events,
                    ..Default::default()
                },
            );
        };
        come_back(&mut app);
        assert!(app.status.starts_with("Saved."), "{}", app.status);

        std::fs::write(&config, &stock).unwrap(); // wiped by an update
        come_back(&mut app);
        assert!(app.status.starts_with("An update had removed"), "{}", app.status);
        assert!(
            std::fs::read_to_string(&config)
                .unwrap()
                .contains("\"r_aspectratio\" \"2.52\"")
        );

        std::fs::write(&config, &stock).unwrap(); // a change that isn't saved yet wins over the old value
        app.value = Some(2.9);
        app.unsaved_since = Some(Instant::now());
        come_back(&mut app);
        assert_eq!((app.value, app.unsaved_since.is_some()), (Some(2.9), true));

        std::fs::remove_file(&config).unwrap();
        assert!(!app.save());
        std::fs::write(&config, &stock).unwrap(); // the cause of the error is gone
        come_back(&mut app);
        assert!(app.status.starts_with("Saved."), "{}", app.status);
        assert!(
            std::fs::read_to_string(&config)
                .unwrap()
                .contains("\"r_aspectratio\" \"2.90\"")
        );

        // Only remembering failed: the game's file is fine, so it isn't written again.
        let written = || std::fs::metadata(&config).unwrap().modified().unwrap();
        let before = written();
        app.problem = true;
        come_back(&mut app);
        assert_eq!((written(), app.problem), (before, false));
        std::fs::remove_dir_all(config.parent().unwrap()).unwrap();
    }

    #[test]
    fn both_numbers_move_together_and_stop_at_the_same_point() {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        // What the FOV and config boxes show, and where they are.
        let shown = |app: &mut App, events| {
            let input = RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(480.0, 316.0))),
                events,
                ..Default::default()
            };
            let tree = frame(app, &ctx, input).platform_output.accesskit_update.unwrap();
            let mut boxes: Vec<_> = tree
                .nodes
                .iter()
                .filter(|(_, node)| node.role() == Role::SpinButton)
                .map(|(_, node)| (node.bounds().unwrap(), node.numeric_value().unwrap()))
                .collect();
            boxes.sort_by(|a, b| a.0.y0.total_cmp(&b.0.y0));
            boxes
        };
        for dragged in [0, 1] {
            let mut app = App {
                files: Some(config::tests::files("together")),
                value: Some(2.0),
                unsaved_since: None,
                status: String::new(),
                problem: false,
            };
            let folder = app.files.as_ref().unwrap().config.parent().unwrap().to_path_buf();
            let at = shown(&mut app, vec![])[dragged].0;
            let mut at = egui::pos2(at.x0 as f32 + 10.0, at.y0 as f32 + 10.0);
            let button = |pos, pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            shown(&mut app, vec![Event::PointerMoved(at)]);
            shown(&mut app, vec![button(at, true)]);
            let mut last = (0.0, 0.0);
            for _ in 0..40 {
                at.x += 7.0;
                let boxes = shown(&mut app, vec![Event::PointerMoved(at)]);
                last = (boxes[0].1, boxes[1].1);
                assert_eq!(to_degrees(last.1).round(), last.0, "config value {}", last.1);
            }
            assert_eq!(last, (119.0, 3.0));
            shown(&mut app, vec![button(at, false)]);
            std::fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn typed_degrees_come_back_the_same_after_saving() {
        for degrees in 60..=150 {
            let saved = round_to(from_degrees(degrees.into()), 2);
            assert_eq!(to_degrees(saved).round(), degrees.into());
        }
        assert_eq!(round_to(from_degrees(90.0), 2), 1.78);
    }

    #[test]
    fn ignores_half_typed_and_out_of_range_numbers() {
        for text in ["", "1", "11", "300", "-90", "abc", "NaN", "inf"] {
            assert_eq!(parse_typed(text, &(90.0..=119.0), 0), None, "{text}");
        }
        assert_eq!(parse_typed(" 110 ", &(90.0..=119.0), 0), Some(110.0));
        assert_eq!(parse_typed("2,157", &(1.78..=3.0), 2), Some(2.16));
        assert_eq!(parse_typed("0", &(1.78..=3.0), 2), None);
    }
}
