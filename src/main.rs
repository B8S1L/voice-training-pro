use eframe::egui;
use voice_training_pro::{app, themes, ui};

struct Window {
    app: app::App,
    theme: Option<usize>,
}

impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.theme != Some(self.app.theme) {
            self.app.t().apply(ctx);
            self.theme = Some(self.app.theme);
        }
        let moving = self.app.tick();
        ui::apply_zoom(&self.app, ctx);
        ui::draw(&mut self.app, ctx);
        if self.theme != Some(self.app.theme) {
            ctx.request_repaint();
        }
        if moving {
            // Slow down while the window is in the background.
            let ms = if ctx.input(|i| i.focused) { 16 } else { 50 };
            ctx.request_repaint_after(std::time::Duration::from_millis(ms));
        } else if self.app.retention_left().is_some() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.shutdown();
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Voice Training Pro")
            .with_app_id("voice-training-pro")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([760.0, 600.0]),
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Voice Training Pro",
        options,
        Box::new(|cc| {
            themes::install_fonts(&cc.egui_ctx);
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            Ok(Box::new(Window { app: app::App::new(None, true), theme: None }))
        }),
    )
}
