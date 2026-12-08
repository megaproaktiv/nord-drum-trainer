// no console window behind the app in Windows release builds
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod analysis;
mod audio;
mod drums;
mod history;
mod midi;
mod model;
mod notation;
mod app;
mod icon;

use std::path::{Path, PathBuf};
use std::time::Instant;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--analyze") {
        let path = args.get(i + 1).expect("--analyze <file>");
        let t = Instant::now();
        match audio::decode(Path::new(path)) {
            Ok(song) => {
                let r = analysis::detect(&song);
                let (early, late) = analysis::drift_check(&song, r.bpm as f64, r.first_beat as f64);
                println!("grid offset first minute {early:.0} ms, last minute {late:.0} ms");
                println!(
                    "duration {:.1}s  bpm {:.2}  first beat {:.3}s  confidence {:.2}  ({:.1}s)",
                    song.duration(),
                    r.bpm,
                    r.first_beat,
                    r.confidence,
                    t.elapsed().as_secs_f32()
                );
            }
            Err(e) => println!("error: {e}"),
        }
        return Ok(());
    }
    if args.iter().any(|a| a == "--version") {
        println!("NordDrum Trainer {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if let Some(i) = args.iter().position(|a| a == "--write-icon") {
        // --write-icon [path] [size]
        let path = args.get(i + 1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("Assets/icon.png"));
        let size = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(icon::SIZE);
        match icon::save_png(&path, size) {
            Ok(()) => println!("icon written to {}", path.display()),
            Err(e) => println!("error: {e}"),
        }
        return Ok(());
    }
    let screenshot = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);

    let mut vp = egui::ViewportBuilder::default()
        .with_title(concat!("NordDrum Trainer v", env!("CARGO_PKG_VERSION")))
        .with_inner_size([1280.0, 840.0])
        .with_min_inner_size([960.0, 640.0])
        .with_icon(std::sync::Arc::new(icon::icon_data()));
    if screenshot.is_some() {
        vp = vp.with_active(false);
        #[cfg(target_os = "windows")]
        {
            vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport: vp, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native(
        "NordDrum Trainer",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, screenshot)))),
    )
}
