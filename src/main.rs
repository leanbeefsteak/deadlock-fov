#![windows_subsystem = "windows"] // no console window behind the app

mod config;

use config::Files;
use eframe::egui;
use std::ffi::c_void;
use std::ops::RangeInclusive;
use std::ptr::null;
use std::time::{Duration, Instant};

const SAVE_DELAY: Duration = Duration::from_millis(300);
/// What can be typed. The slider covers the useful part of it.
const DEGREES: RangeInclusive<f64> = 60.0..=150.0;
const RATIO: RangeInclusive<f64> = 1.0..=7.0;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([480.0, 190.0])
            .with_resizable(false),
        ..Default::default()
    };
    let result = eframe::run_native("Deadlock FOV", options, Box::new(|_| Ok(Box::new(App::new()))));
    if let Err(error) = &result {
        show_error(&format!(
            "Deadlock FOV couldn't open its window.\n\n{error}\n\nUpdating your graphics driver may help."
        ));
    }
    result
}

/// A plain Windows message box, for when our own window can't open.
fn show_error(text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(window: *const c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    const ERROR_ICON: u32 = 0x10;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // SAFETY: both strings end in a zero and outlive the call; a null window means no owner.
    unsafe { MessageBoxW(null(), wide(text).as_ptr(), wide("Deadlock FOV").as_ptr(), ERROR_ICON) };
}

struct App {
    /// None when startup failed: the controls are hidden so they can't overwrite the remembered value.
    files: Option<Files>,
    value: Option<f64>,
    unsaved_since: Option<Instant>,
    status: String,
}

impl App {
    fn new() -> Self {
        match Files::find().and_then(|files| files.load().map(|loaded| (files, loaded))) {
            Ok((files, loaded)) => Self {
                files: Some(files),
                value: loaded.value,
                unsaved_since: None,
                status: with_warning(
                    match loaded.value {
                        Some(_) if loaded.restored => {
                            "An update had removed your FOV. It's back; restart Deadlock if it's open."
                        }
                        Some(_) => "Loaded from your game config.",
                        None => "No custom FOV set. Move the slider or type a number.",
                    },
                    loaded.remembered,
                ),
            },
            Err(error) => Self {
                files: None,
                value: None,
                unsaved_since: None,
                status: format!("{error}\nClose and reopen this app to try again."),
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
            Ok(remembered) => with_warning("Saved. Restart Deadlock to see it.", *remembered),
            Err(error) => format!("Not saved. {error}"),
        };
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

        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                if self.files.is_none() {
                    ui.heading("Deadlock FOV");
                    ui.add_space(8.0);
                    ui.label(&self.status);
                    return;
                }
                let before = value;
                let fov_label = ui.columns(2, |columns| {
                    let fov = columns[0].vertical_centered(|ui| {
                        let label = ui.label("FOV in degrees (estimate)");
                        // Rounded to what is shown, so clicking in and out without typing changes nothing.
                        let mut degrees = to_degrees(value).round();
                        if number_box(ui, &mut degrees, DEGREES, 0).labelled_by(label.id).changed() {
                            value = from_degrees(degrees.clamp(*DEGREES.start(), *DEGREES.end()));
                        }
                        label.id
                    });
                    columns[1].vertical_centered(|ui| {
                        let label = ui.label("Value in the game config");
                        let mut ratio = round_to(value, 2);
                        if number_box(ui, &mut ratio, RATIO, 2).labelled_by(label.id).changed() {
                            value = ratio.clamp(*RATIO.start(), *RATIO.end());
                        }
                    });
                    fov.inner
                });
                ui.add_space(8.0);

                ui.spacing_mut().slider_width = ui.available_width();
                let slider = egui::Slider::new(&mut value, normal..=normal * 1.7)
                    .step_by(0.01)
                    .show_value(false)
                    .clamping(egui::SliderClamping::Edits); // a typed value outside the range stays as it is
                ui.add(slider).labelled_by(fov_label);
                if value != before {
                    self.value = Some(value);
                    self.unsaved_since = Some(Instant::now());
                }
                ui.small("Click a number to type your own: 60 to 150 degrees, or a value from 1 to 7.");
                ui.small("The degrees assume the in-game Camera FOV is 90.");
                ui.add_space(8.0);
                ui.label(&self.status);
            });
        });
        self.autosave(ui.ctx()); // again here, so a change made in the closing frame isn't lost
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

fn with_warning(status: &str, remembered: bool) -> String {
    if remembered {
        return status.into();
    }
    format!("{status}\nIt couldn't be remembered, so the next game update will remove it.")
}

/// A number you can click to type into, or drag.
fn number_box(ui: &mut egui::Ui, value: &mut f64, range: RangeInclusive<f64>, decimals: usize) -> egui::Response {
    ui.style_mut().drag_value_text_style = egui::TextStyle::Heading;
    ui.add(
        egui::DragValue::new(value)
            .range(range.clone())
            .clamp_existing_to_range(false)
            .speed(0.1_f64.powi(decimals as i32))
            .fixed_decimals(decimals)
            .custom_parser(move |text| parse_typed(text, &range, decimals)),
    )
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
