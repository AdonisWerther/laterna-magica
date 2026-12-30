#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use spektrafilm_studio::StudioEngine;
use video_magica::app::VideoMagicaApp;
use video_magica::cli::{
    HELP_TEXT, LaunchMode, parse_args, run_export, run_self_test,
};
use video_magica::payload::{APP_VERSION, Runtime};

fn main() {
    let mode = match parse_args(std::env::args_os().skip(1)) {
        Ok(mode) => mode,
        Err(error) => {
            eprintln!("Video Magica: {error}");
            std::process::exit(2);
        }
    };
    let code = match mode {
        LaunchMode::Help => {
            println!("{HELP_TEXT}");
            0
        }
        LaunchMode::Version => {
            println!("VideoMagica {APP_VERSION}");
            0
        }
        LaunchMode::SelfTest { report, output } => run_selftest_cli(report, output),
        LaunchMode::Export(options) => run_export_cli(&options),
        LaunchMode::Gui { initial_file } => run_gui(initial_file),
    };
    std::process::exit(code);
}

fn run_selftest_cli(report_path: Option<PathBuf>, output: Option<PathBuf>) -> i32 {
    let runtime = match Runtime::prepare() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("Video Magica runtime error: {error:#}");
            return 1;
        }
    };
    let report = match run_self_test(&runtime, output.as_deref()) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("Video Magica self-test failed: {error}");
            return 1;
        }
    };
    let json = serde_json::to_string_pretty(&report).unwrap_or_else(|_| "{}".to_string());
    println!("{json}");
    if let Some(path) = report_path {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        if let Err(error) = std::fs::write(&path, format!("{json}\n")) {
            eprintln!("Failed to write report {}: {error}", path.display());
            return 1;
        }
    }
    if report.ok {
        0
    } else {
        eprintln!("Video Magica self-test failed: {}", report.errors.join("; "));
        1
    }
}

fn run_export_cli(options: &video_magica::cli::ExportOptions) -> i32 {
    let runtime = match Runtime::prepare() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("Video Magica runtime error: {error:#}");
            return 1;
        }
    };
    match run_export(&runtime, options) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Video Magica export failed: {error:#}");
            1
        }
    }
}

fn run_gui(initial_file: Option<PathBuf>) -> i32 {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .try_init();

    let runtime = match Runtime::prepare() {
        Ok(runtime) => runtime,
        Err(error) => {
            show_error_dialog(&format!(
                "Video Magica konnte seine Laufzeitumgebung nicht vorbereiten:\n\n{error:#}"
            ));
            return 1;
        }
    };
    let engine = match StudioEngine::new(&runtime.data_dir) {
        Ok(engine) => Arc::new(engine),
        Err(error) => {
            show_error_dialog(&format!(
                "Laterna-Magica-Engine konnte nicht initialisiert werden:\n\n{error:#}"
            ));
            return 1;
        }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("Video Magica v{APP_VERSION}"))
            .with_icon(Arc::new(spektrafilm_gui::theme::load_app_icon()))
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([780.0, 520.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Video Magica",
        options,
        Box::new(move |cc| {
            Ok(Box::new(VideoMagicaApp::new(
                cc,
                runtime,
                engine,
                initial_file,
            )))
        }),
    );
    match result {
        Ok(()) => 0,
        Err(error) => {
            show_error_dialog(&format!("Video Magica konnte nicht starten:\n\n{error}"));
            1
        }
    }
}

fn show_error_dialog(message: &str) {
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Video Magica")
        .set_description(message)
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}
