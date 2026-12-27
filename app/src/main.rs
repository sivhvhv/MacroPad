// No console window in the release build.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod arduino;
mod autostart;
mod boards;
mod device;
mod edit;
mod keys;
mod model;
mod picture;
#[cfg(debug_assertions)]
mod shots;
#[cfg(test)]
mod tests;
mod theme;
#[cfg(test)]
mod ui_tests;
mod wizard;

use eframe::egui;

fn main() -> eframe::Result {
    // Empty card readers must not trigger a Windows message.
    unsafe { windows_sys::Win32::System::Diagnostics::Debug::SetErrorMode(windows_sys::Win32::System::Diagnostics::Debug::SEM_FAILCRITICALERRORS) };
    // Without a console, an error would be invisible.
    std::panic::set_hook(Box::new(|e| error(&e.to_string())));
    let background = std::env::args().any(|a| a == autostart::BACKGROUND);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("MacroPad").with_inner_size([1204.0, 801.0]).with_min_inner_size([1184.0, 600.0])
            .with_icon(theme::icon()).with_drag_and_drop(true).with_active(!background),
        centered: true,
        ..Default::default()
    };
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::args().skip_while(|a| a != "--shots").nth(1) { return shots::run(options, folder.into()); }
    if autostart::already_running(background) { return Ok(()); }
    let result = eframe::run_native("MacroPad", options, Box::new(|cc| {
        let mut app = app::App::new(&cc.egui_ctx, app::settings_folder());
        app.background = background;
        app.start_search();
        Ok(Box::new(app))
    }));
    if let Err(e) = &result { error(&e.to_string()); }
    result
}

fn error(text: &str) {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("MacroPad").set_description(format!("Unexpected error:\n\n{text}")).show();
}
