//! Ventana de HyprBind Doctor. Usa el mismo motor y los mismos textos que la terminal.

mod window;

use adw::prelude::*;
use hyprbind_doctor::run_inside;
use hyprbind_doctor::text::Lang;
use std::process::ExitCode;

const APP_ID: &str = "io.github.Wxtroll.HyprbindDoctor";

fn main() -> ExitCode {
    // Antes de tocar GTK: dentro del aislamiento no hay pantalla.
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let Some(code) = run_inside(&args) {
        return code;
    }

    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|app| {
        let css = adw::gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        if let Some(display) = adw::gtk::gdk::Display::default() {
            // Por encima del tema de cada persona: si cambiara el color de los botones, el dibujo mentiría.
            let priority = adw::gtk::STYLE_PROVIDER_PRIORITY_USER + 1;
            adw::gtk::style_context_add_provider_for_display(&display, &css, priority);
        }
        app.set_accels_for_action("win.reload", &["F5", "<Ctrl>r"]);
        app.set_accels_for_action("win.copy", &["<Ctrl><Shift>c"]);
        app.set_accels_for_action("window.close", &["<Ctrl>w", "<Ctrl>q"]);
    });
    app.connect_activate(|app| match app.active_window() {
        Some(window) => window.present(),
        None => window::open(app, Lang::detect(|name| std::env::var(name).ok())),
    });
    ExitCode::from(app.run().get())
}
