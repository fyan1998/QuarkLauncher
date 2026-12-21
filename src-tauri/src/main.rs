#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod auth;
mod cloud;
mod common;
#[cfg(feature = "test-ui")]
mod demo;
mod desktop;
mod kuake;
#[cfg(test)]
mod live;
mod media;
mod native;
mod notice;
mod transfer;

use tauri::{DragDropEvent, Manager, WindowEvent};
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("-V" | "--version") => {
            println!("QuarkLauncher {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some("--kuake-version") => {
            if kuake::check_version().is_err() {
                eprintln!("Bundled kuake CLI unavailable or invalid. Reinstall QuarkLauncher.");
                std::process::exit(1);
            }
            println!("kuake {}", kuake::VERSION);
            return;
        }
        Some("--notice") => {
            print!(
                "{}",
                notice::text(&std::env::args().nth(2).unwrap_or_default())
            );
            return;
        }
        Some("--help" | "-h") => {
            println!(
                "QuarkLauncher {}\n\
                Independent, free Ubuntu alternative for Quark Drive.\n\
                Review the notice and confirm platform permissions before use.\n\n\
                quarklauncher [--background | --use-kuake]\n\
                quarklauncher --inspect-cli | --import-cli | --run-queue\n\
                quarklauncher --notice [en] | --version | --kuake-version | --help\n\n\
                --kuake-version  Verify the bundled CLI offline and report its version\n\
                --use-kuake    Use the local kuake CLI session for this launch\n\
                --inspect-cli  Verify legacy jobs against the drive, without adding them\n\
                --import-cli   Import inactive CLI jobs and start the queue\n\
                --run-queue    Resume jobs for the previously selected account",
                env!("CARGO_PKG_VERSION")
            );
            return;
        }
        _ => {}
    }
    if transfer::batch::invoke() {
        return;
    }
    let state = match desktop::Desktop::new() {
        Ok(value) => value,
        Err(e) => {
            eprintln!("QuarkLauncher: {e}");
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
        .expect("QuarkLauncher runtime");
}
