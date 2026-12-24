//! Starts GameRune.

// No console window next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{path::PathBuf, time::Duration};

use eframe::egui::{self, IconData, ViewportBuilder};
use gamerune::{
    core::{Core, Wiring},
    theme, win,
    window::App,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

const TITLE: &str = "GameRune";

struct Window(App);

impl eframe::App for Window {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.0.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.0.ui(ui);
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        theme::FLOOR.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.0.core.shut_down();
    }
}

/// `--data <folder>` keeps a second, separate GameRune, for example on a
/// memory stick.
fn data_dir() -> Option<PathBuf> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "--data") {
        return args.next().map(PathBuf::from);
    }
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("GameRune"))
}

fn icon() -> IconData {
    // 64 by 64 pixels, four bytes each. Made by assets/icon.py.
    IconData {
        rgba: include_bytes!("../assets/icon.rgba").to_vec(),
        width: 64,
        height: 64,
    }
}

fn main() {
    if let Err(e) = run() {
        win::complain(TITLE, &format!("GameRune could not start.\n\n{e}"));
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let data = data_dir().ok_or("no data folder")?;
    let Some(_running) = win::only_one(&data) else {
        win::show_running(TITLE);
        return Ok(());
    };
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(TITLE)
            .with_icon(icon())
            // We draw our own title bar, see window/frame.rs.
            .with_decorations(false)
            .with_inner_size([1120.0, 700.0])
            .with_min_inner_size([860.0, 540.0]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx, win::wants_stillness());
            if let Ok(RawWindowHandle::Win32(window)) = cc.window_handle().map(|h| h.as_raw()) {
                let edge = theme::RAISED;
                win::dress(window.hwnd.get(), [edge.r(), edge.g(), edge.b()]);
            }
            let ctx = cc.egui_ctx.clone();
            let wake = move |within: Duration| ctx.request_repaint_after(within);
            let core = Core::open(&data, Wiring::real(), wake)?;
            Ok(Box::new(Window(App::new(core))))
        }),
    )?;
    Ok(())
}
