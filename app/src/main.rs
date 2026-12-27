// Im fertigen Programm kein Konsolenfenster öffnen.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod arduino;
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
    // Leere Kartenleser sollen keine Windows-Meldung auslösen.
    unsafe { windows_sys::Win32::System::Diagnostics::Debug::SetErrorMode(windows_sys::Win32::System::Diagnostics::Debug::SEM_FAILCRITICALERRORS) };
    // Ohne Konsole wäre ein Fehler sonst unsichtbar.
    std::panic::set_hook(Box::new(|e| error(&e.to_string())));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("MacroPad").with_inner_size([1204.0, 801.0]).with_min_inner_size([1184.0, 600.0])
            .with_icon(theme::icon()).with_drag_and_drop(true),
        centered: true,
        ..Default::default()
    };
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::args().skip_while(|a| a != "--shots").nth(1) { return shots::run(options, folder.into()); }
    let result = eframe::run_native("MacroPad", options, Box::new(|cc| {
        let app = app::App::new(&cc.egui_ctx, app::settings_folder());
        app.start_search();
        Ok(Box::new(app))
    }));
    if let Err(e) = &result { error(&e.to_string()); }
    result
}

fn error(text: &str) {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("MacroPad").set_description(format!("Unerwarteter Fehler:\n\n{text}")).show();
}
