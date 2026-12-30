#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use voice_training_pro::{app, themes, ui, update};

struct Window {
    app: app::App,
    theme: Option<usize>,
    /// Program to start once this window has closed.
    relaunch: Rc<RefCell<Option<PathBuf>>>,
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
        let u = &mut self.app.updater;
        if std::mem::take(&mut u.restart) {
            *self.relaunch.borrow_mut() = Some(u.target.path.clone());
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if u.busy() || u.due() {
            ctx.request_repaint_after(Duration::from_millis(150));
        } else if u.scheduled() {
            ctx.request_repaint_after(Duration::from_secs(600));
        }
        if self.theme != Some(self.app.theme) {
            ctx.request_repaint();
        }
        if moving {
            // Slow down while the window is in the background.
            let ms = if ctx.input(|i| i.focused) { 16 } else { 50 };
            ctx.request_repaint_after(std::time::Duration::from_millis(ms));
        } else if self.app.reconnecting() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        } else if self.app.retention_left().is_some() {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.app.shutdown();
    }
}

/// The brand mark as a window icon.
fn icon() -> egui::IconData {
    const N: usize = 64;
    let mut rgba = vec![0u8; N * N * 4];
    let bars = [8.0, 16.0, 22.0, 13.0, 7.0];
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = ((x as f32 + 0.5) / 2.0, (y as f32 + 0.5) / 2.0);
            let (cx, cy) = (fx.clamp(8.0, 24.0), fy.clamp(8.0, 24.0));
            if (fx - cx).hypot(fy - cy) > 8.0 {
                continue;
            }
            let bar = bars.iter().enumerate().any(|(i, h)| (fx - (7.0 + i as f32 * 4.5)).abs() <= 1.1 && (fy - 16.0).abs() <= h / 2.0);
            let c = if bar { [255, 255, 255, 255] } else { [0x4f, 0x8c, 0xff, 255] };
            rgba[(y * N + x) * 4..][..4].copy_from_slice(&c);
        }
    }
    egui::IconData { rgba, width: N as u32, height: N as u32 }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Voice Training Pro")
            .with_app_id("voice-training-pro")
            .with_icon(icon())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([760.0, 600.0]),
        persist_window: false,
        ..Default::default()
    };
    let relaunch = Rc::new(RefCell::new(None));
    let slot = relaunch.clone();
    let result = eframe::run_native(
        "Voice Training Pro",
        options,
        Box::new(|cc| {
            themes::install_fonts(&cc.egui_ctx);
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            let mut app = app::App::new(None, true);
            let target = update::Target::detect();
            let old = target.clone();
            // After a restart the previous program may take a moment to exit.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                update::clean_up(&old);
            });
            app.updater.start(target);
            Ok(Box::new(Window { app, theme: None, relaunch: slot }))
        }),
    );
    if let Some(path) = relaunch.borrow_mut().take() {
        if let Err(e) = update::relaunch(&path) {
            eprintln!("Could not restart: {e}");
        }
    }
    result
}
