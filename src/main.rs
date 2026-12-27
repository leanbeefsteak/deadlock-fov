#![windows_subsystem = "windows"] // no console window behind the app

mod config;

use config::Files;
use eframe::egui;
use std::time::{Duration, Instant};

const SAVE_DELAY: Duration = Duration::from_millis(300);

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([480.0, 170.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native("Deadlock FOV", options, Box::new(|_| Ok(Box::new(App::new()))))
}

struct App {
    /// None when startup failed: the slider stays off so it can't overwrite the remembered value.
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
                status: match loaded.value {
                    Some(_) if loaded.restored => {
                        "An update had removed your FOV. It's back; restart Deadlock if it's open."
                    }
                    Some(_) => "Loaded from your game config.",
                    None => "No custom FOV set. Move the slider to add one.",
                }
                .into(),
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
            Ok(()) => "Saved. Restart Deadlock to see it.".into(),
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
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.autosave(ctx); // runs even while minimised
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let monitor = ui.input(|i| i.viewport().monitor_size).filter(|size| size.x > size.y);
        let normal = monitor.map_or(16.0 / 9.0, |size| f64::from(size.x / size.y));
        let normal = (normal * 100.0).round() / 100.0;
        let mut value = self.value.unwrap_or(normal);

        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                // The game's 90 is taken as the width on a 16:9 screen; a wider ratio adds to the sides.
                let degrees = (value * 9.0 / 16.0).atan().to_degrees() * 2.0;
                let text = if self.files.is_some() {
                    format!("about {degrees:.0}° FOV  ({value:.2})")
                } else {
                    "Deadlock FOV".into()
                };
                let label = ui.label(egui::RichText::new(text).size(24.0));
                ui.small("Degrees are an estimate, with the in-game Camera FOV at 90.");
                ui.add_space(8.0);

                ui.spacing_mut().slider_width = ui.available_width();
                let slider = egui::Slider::new(&mut value, normal..=normal * 1.7)
                    .step_by(0.01)
                    .show_value(false)
                    .clamping(egui::SliderClamping::Edits); // a hand-typed value outside the range stays as it is
                if ui
                    .add_enabled(self.files.is_some(), slider)
                    .labelled_by(label.id)
                    .changed()
                {
                    self.value = Some(value);
                    self.unsaved_since = Some(Instant::now());
                }
                ui.add_space(8.0);
                ui.label(&self.status);
            });
        });
        self.autosave(ui.ctx()); // again here, so a change made in the closing frame isn't lost
    }
}
