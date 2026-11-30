mod app;
mod desktop_entries;
mod mimetype_manager;
mod model;

use app::{PickDefApp, PickDefContent};
use desktop_entries::DesktopEntryManager;
use gpui_kit_assets::Assets;
use gpui_linux_look_and_feel::{
    AppWindow, HeaderBar,
    gpui::{AnyView, App, AppContext as _, WindowOptions},
    gpui_component::Root,
    init, window_options,
};
use mimetype_manager::{MimeApps, XdgDirs};

const TITLE: &str = "Pick Default App";

fn main() {
    let xdg = XdgDirs::from_env().unwrap_or_else(|e| {
        eprintln!("Failed to locate XDG directories: {e}");
        std::process::exit(1);
    });
    let locales = freedesktop_desktop_entry::get_languages_from_env();
    let desktop = DesktopEntryManager::load(&xdg.application_dirs(), &locales);
    let mime = MimeApps::load(xdg);

    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx: &mut App| {
            if let Err(e) = init(cx) {
                eprintln!("theme not applied: {e}");
            }
            let options = WindowOptions {
                app_id: Some("pick_def_app".into()),
                ..window_options(cx)
            };
            let opened = cx.open_window(options, |window, cx| {
                window.set_window_title(TITLE);
                let app = cx.new(|cx| PickDefApp::new(desktop, mime, window, cx));
                let search = app.read(cx).search.clone();
                let content = cx.new(|cx| PickDefContent::new(app.clone(), cx));
                let shell = cx.new(|cx| {
                    AppWindow::new(window, cx)
                        .header(move |_, _| HeaderBar::new().title(TITLE).search(search.clone()))
                        .sidebar(AnyView::from(app))
                        .content(AnyView::from(content))
                });
                cx.new(|cx| Root::new(shell, window, cx))
            });
            if let Err(e) = opened {
                eprintln!("could not open the window: {e}");
                cx.quit();
            }
        });
}
