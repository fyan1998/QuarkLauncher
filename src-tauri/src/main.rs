#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod auth;
mod cloud;
mod common;
#[cfg(feature = "test-ui")]
mod demo;
mod desktop;
#[cfg(test)]
mod live;
mod media;
mod native;
mod transfer;

use tauri::{DragDropEvent, Manager, WindowEvent};
fn main() {
    if transfer::batch::invoke() {
        return;
    }
    let state = match desktop::Desktop::new() {
        Ok(value) => value,
        Err(e) => {
            eprintln!("i-kuake: {e}");
            std::process::exit(1)
        }
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            native::present(app)
        }))
        .manage(state)
        .setup(|app| {
            #[cfg(feature = "test-ui")]
            demo::start(app.handle());
            native::update_tray(app.handle());
            if !std::env::args().any(|v| v == "--background")
                || app.tray_by_id("main-tray").is_none()
            {
                native::present(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let app = window.app_handle();
            let state = app.state::<desktop::Desktop>();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    if state.settings.read().tray && app.tray_by_id("main-tray").is_some() {
                        let _ = window.hide();
                    } else {
                        desktop::exit(app)
                    }
                }
                WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
                    state.drop_files(app, paths.clone())
                }
                _ => (),
            }
        })
        .invoke_handler(tauri::generate_handler![desktop::rpc])
        .run(tauri::generate_context!())
        .expect("i-kuake runtime");
}
