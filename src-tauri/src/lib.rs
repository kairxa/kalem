#[cfg(target_os = "android")]
mod mobile;

mod commands;
pub mod core;
#[cfg(feature = "ai")]
pub use kalem_ai::mcp;
#[cfg(desktop)]
pub mod update_source;

#[cfg(any(feature = "sync", feature = "publish"))]
pub use kalem_net as net;
#[cfg(any(feature = "sync", feature = "publish"))]
const _: () = assert!(cfg!(kalem_staging) == kalem_net::IS_STAGING);
#[cfg(all(feature = "publish", not(target_os = "android")))]
#[used]
static PUBLISH_CLIENT_LINK: &[u8] = kalem_publish_client::KALEM_PUBLISH_CLIENT_MARKER;
#[cfg(all(feature = "publish", not(target_os = "android")))]
pub use kalem_publish as publish;
#[cfg(all(feature = "publish", not(target_os = "android")))]
const _: () = assert!(cfg!(kalem_staging) == kalem_publish::IS_STAGING);
#[cfg(feature = "sync")]
#[used]
static SYNC_ENGINE_LINK: &[u8] = kalem_sync_engine::KALEM_SYNC_ENGINE_MARKER;
#[cfg(feature = "sync")]
const _: () = assert!(cfg!(kalem_staging) == kalem_sync_shell::IS_STAGING);
#[cfg(feature = "sync")]
mod sync;

use tauri::{Manager, WebviewWindowBuilder};

pub fn current_flavour() -> crate::core::update::Flavour {
    if cfg!(feature = "ai") {
        crate::core::update::Flavour::Ai
    } else {
        crate::core::update::Flavour::Plain
    }
}

pub const fn preview_build() -> bool {
    #[cfg(feature = "sync")]
    {
        crate::sync::preview_build()
    }
    #[cfg(not(feature = "sync"))]
    {
        false
    }
}

pub fn profile() -> Option<String> {
    std::env::var("KALEM_PROFILE")
        .ok()
        .filter(|p| valid_profile(p))
}

fn valid_profile(p: &str) -> bool {
    !p.is_empty() && p.len() <= 32 && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(all(target_os = "android", any(feature = "sync", feature = "publish")))]
    kalem_net::android::register_bridge(kalem_net::android::AndroidNetBridge {
        keystore_get: mobile::keystore_get,
        keystore_set: mobile::keystore_set,
        keystore_delete: mobile::keystore_delete,
        open_in_browser: mobile::open_in_browser,
    });
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let profile = profile();
    #[cfg(desktop)]
    let builder = {
        let mut builder = builder;
        if profile.is_none() {
            builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }));
        }
        builder
    };
    let builder = builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::new().build());
    #[cfg(desktop)]
    let builder = {
        let window_state = match &profile {
            Some(p) => tauri_plugin_window_state::Builder::new()
                .with_filename(format!(".window-state-{p}.json")),
            None => tauri_plugin_window_state::Builder::new(),
        };
        builder
            .plugin(window_state.build())
            .plugin(tauri_plugin_updater::Builder::new().build())
    };
    let builder = builder
        .manage(commands::AppState::default())
        .invoke_handler(commands::handler())
        .register_asynchronous_uri_scheme_protocol("kalem-asset", |ctx, request, responder| {
            let root = ctx.app_handle().state::<commands::AppState>().root();
            let path = request.uri().path();
            let raw = path.strip_prefix('/').unwrap_or(path).to_string();
            let origin = request
                .headers()
                .get("Origin")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(asset_response(root.as_deref(), &raw, origin.as_deref()));
            });
        });
    #[cfg(target_os = "macos")]
    let builder = builder.menu(mac::menu).on_menu_event(mac::on_menu_event);
    builder
        .setup(move |app| {
            commands::report::install_panic_hook(app.handle());
            #[cfg(target_os = "android")]
            {
                let recover_handle = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    commands::project_delete::recover_delete_quarantine(&recover_handle);
                });
            }
            #[cfg(all(feature = "sync", target_os = "android"))]
            if let Ok(dir) = app.path().app_local_data_dir() {
                crate::sync::set_android_staging_dir(dir);
            }
            #[cfg(all(
                feature = "sync",
                any(windows, target_os = "linux", target_os = "android")
            ))]
            if crate::sync::runtime_available(&app.config().identifier) {
                let state = app.state::<commands::AppState>();
                if let Some(guard) = kalem_sync_shell::connectivity::install(
                    &state.sync,
                    #[cfg(target_os = "android")]
                    mobile::start_network_monitor,
                ) {
                    app.manage(guard);
                }
            }
            #[cfg(desktop)]
            if core::update::disabled_here(preview_build()).is_none() {
                let name = app.package_info().name.clone();
                std::thread::spawn(move || {
                    let n = core::update::prune_temp(
                        &std::env::temp_dir(),
                        &name,
                        std::time::Duration::from_secs(600),
                    );
                    if n > 0 {
                        core::log(&format!("update: removed {n} old update folder(s)"));
                    }
                });
            }
            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == "main")
                .cloned()
                .expect("tauri.conf.json defines the main window");
            let window = WebviewWindowBuilder::from_config(app.handle(), &config)?;
            #[cfg(desktop)]
            let window = if let Some(p) = &profile {
                let dir = app.path().app_local_data_dir()?.join("profiles").join(p);
                window.data_directory(dir)
            } else {
                window
            };
            #[cfg(any(windows, target_os = "macos"))]
            let window = window.transparent(true);
            #[cfg(target_os = "macos")]
            let window = window
                .decorations(true)
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .traffic_light_position(tauri::LogicalPosition::new(12.0, 20.0))
                .hidden_title(true);
            #[cfg(desktop)]
            let window = window.background_color(commands::window::OPAQUE_BG);
            #[cfg(desktop)]
            let main = window.build()?;
            #[cfg(desktop)]
            main.set_background_color(Some(commands::window::OPAQUE_BG))?;
            #[cfg(mobile)]
            window.build()?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Kalem")
        .run(|app, event| match event {
            tauri::RunEvent::Exit => {
                app.state::<commands::AppState>().close_project();
            }
            #[cfg(all(feature = "sync", target_os = "android"))]
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::Suspended,
                ..
            } => {
                if let Some(worker) = app.state::<commands::AppState>().sync.get() {
                    worker.send(crate::sync::worker::Msg::AppBackground);
                }
            }
            #[cfg(all(feature = "sync", target_os = "android"))]
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::Resumed,
                ..
            } => {
                if let Some(worker) = app.state::<commands::AppState>().sync.get() {
                    worker.send(crate::sync::worker::Msg::AppForeground);
                }
            }
            _ => {}
        });
}

fn app_origin(origin: &str) -> bool {
    matches!(
        origin,
        "http://tauri.localhost" | "https://tauri.localhost" | "tauri://localhost"
    ) || (cfg!(debug_assertions) && origin == "http://127.0.0.1:5173")
}

fn asset_response(
    root: Option<&std::path::Path>,
    raw: &str,
    origin: Option<&str>,
) -> tauri::http::Response<Vec<u8>> {
    use crate::core::assets::{Served, serve};
    let served = match root {
        Some(root) => serve(&core::fs::StdFs, root, raw, core::fs::canonical),
        None => Served::NotFound,
    };
    let builder = tauri::http::Response::builder();
    let response = match served {
        Served::Ok { bytes, mime } => {
            let builder = match origin.filter(|o| app_origin(o)) {
                Some(o) => builder.header("Access-Control-Allow-Origin", o),
                None => builder,
            };
            builder
                .status(200)
                .header("Content-Type", mime)
                .header("X-Content-Type-Options", "nosniff")
                .header("Cache-Control", "no-cache")
                .body(bytes)
        }
        Served::Forbidden => builder.status(403).body(Vec::new()),
        Served::NotFound => builder.status(404).body(Vec::new()),
    };
    response.expect("a valid response")
}

#[cfg(test)]
mod tests {
    #[test]
    fn profiles_are_file_name_safe() {
        assert!(super::valid_profile("dev"));
        assert!(super::valid_profile("smoke-2"));
        for bad in ["", "../x", "a b", "a/b", "é"] {
            assert!(!super::valid_profile(bad), "{bad}");
        }
    }

    #[test]
    fn asset_responses() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("_assets")).unwrap();
        std::fs::write(dir.path().join("_assets/x.png"), b"png bytes").unwrap();
        let ok = super::asset_response(Some(dir.path()), "_assets%2Fx.png", None);
        assert_eq!(ok.status(), 200);
        assert_eq!(ok.body(), b"png bytes");
        let h = ok.headers();
        assert_eq!(h["Content-Type"], "image/png");
        assert_eq!(h["X-Content-Type-Options"], "nosniff");
        assert_eq!(h["Cache-Control"], "no-cache");
        let refused = super::asset_response(Some(dir.path()), "..%2Fx.png", None);
        assert_eq!(refused.status(), 403);
        assert!(refused.body().is_empty());
        let missing = super::asset_response(Some(dir.path()), "_assets/y.png", None);
        assert_eq!(missing.status(), 404);
        assert_eq!(
            super::asset_response(None, "_assets/x.png", None).status(),
            404
        );
    }

    #[test]
    fn research_pdfs_and_cors() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("research")).unwrap();
        std::fs::create_dir(dir.path().join("manuscript")).unwrap();
        let pdf = b"%PDF-1.4 bytes";
        std::fs::write(dir.path().join("research/Ferry timetable 1989.pdf"), pdf).unwrap();
        std::fs::write(dir.path().join("manuscript/x.pdf"), pdf).unwrap();
        let raw = "research%2FFerry%20timetable%201989.pdf";
        let ok = super::asset_response(Some(dir.path()), raw, Some("http://tauri.localhost"));
        assert_eq!(ok.status(), 200);
        assert_eq!(ok.body(), pdf);
        let h = ok.headers();
        assert_eq!(h["Content-Type"], "application/pdf");
        assert_eq!(h["X-Content-Type-Options"], "nosniff");
        assert_eq!(h["Cache-Control"], "no-cache");
        assert_eq!(h["Access-Control-Allow-Origin"], "http://tauri.localhost");
        for o in ["https://tauri.localhost", "tauri://localhost"] {
            let r = super::asset_response(Some(dir.path()), raw, Some(o));
            assert_eq!(r.headers()["Access-Control-Allow-Origin"], o);
        }
        let dev = super::asset_response(Some(dir.path()), raw, Some("http://127.0.0.1:5173"));
        assert_eq!(
            dev.headers().contains_key("Access-Control-Allow-Origin"),
            cfg!(debug_assertions),
            "the dev server's origin only in debug builds"
        );
        for o in [
            Some("https://example.org"),
            Some("null"),
            Some("http://tauri.localhost.evil"),
            None,
        ] {
            let r = super::asset_response(Some(dir.path()), raw, o);
            assert_eq!(r.status(), 200);
            assert!(
                !r.headers().contains_key("Access-Control-Allow-Origin"),
                "{o:?}"
            );
        }
        let app = Some("http://tauri.localhost");
        for (raw, status) in [
            ("manuscript%2Fx.pdf", 403),
            ("..%2Fkalem.yaml", 403),
            ("research%2Fmissing.pdf", 404),
        ] {
            let r = super::asset_response(Some(dir.path()), raw, app);
            assert_eq!(r.status(), status, "{raw}");
            assert!(
                !r.headers().contains_key("Access-Control-Allow-Origin"),
                "{raw}"
            );
        }
    }

    #[test]
    fn csp_img_src_is_exact() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = conf["app"]["security"]["csp"].as_str().unwrap();
        let img = csp
            .split(';')
            .map(str::trim)
            .find(|d| d.starts_with("img-src "))
            .unwrap();
        assert_eq!(
            img,
            "img-src 'self' data: blob: kalem-asset: http://kalem-asset.localhost"
        );
        let connect = csp
            .split(';')
            .map(str::trim)
            .find(|d| d.starts_with("connect-src "))
            .unwrap();
        assert_eq!(
            connect,
            "connect-src 'self' ipc: http://ipc.localhost kalem-asset: http://kalem-asset.localhost"
        );
        assert_eq!(
            csp,
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; \
             connect-src 'self' ipc: http://ipc.localhost kalem-asset: \
             http://kalem-asset.localhost; img-src 'self' data: blob: kalem-asset: \
             http://kalem-asset.localhost; style-src 'self' 'unsafe-inline'; font-src 'self' data:; \
             object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
            "no other directive changed"
        );
        assert_eq!(
            conf["app"]["security"]["freezePrototype"],
            serde_json::Value::Bool(true)
        );
    }

    #[test]
    fn the_main_window_leaves_file_drops_to_the_webview() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let main = conf["app"]["windows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["label"] == "main")
            .expect("the main window");
        assert_eq!(main["dragDropEnabled"], serde_json::Value::Bool(false));
        let parsed: tauri::utils::config::WindowConfig =
            serde_json::from_value(main.clone()).unwrap();
        assert!(!parsed.drag_drop_enabled);
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use tauri::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
    use tauri::{AppHandle, Manager, Wry};

    const QUIT: &str = "kalem-quit";

    pub fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
        let quit = MenuItem::with_id(app, QUIT, "Quit Kalem", true, Some("CmdOrCtrl+Q"))?;
        let app_menu = Submenu::with_items(
            app,
            "Kalem",
            true,
            &[
                &PredefinedMenuItem::about(app, None, None)?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::hide(app, None)?,
                &PredefinedMenuItem::hide_others(app, None)?,
                &PredefinedMenuItem::show_all(app, None)?,
                &PredefinedMenuItem::separator(app)?,
                &quit,
            ],
        )?;
        let edit = Submenu::with_items(
            app,
            "Edit",
            true,
            &[
                &PredefinedMenuItem::cut(app, None)?,
                &PredefinedMenuItem::copy(app, None)?,
                &PredefinedMenuItem::paste(app, None)?,
                &PredefinedMenuItem::select_all(app, None)?,
            ],
        )?;
        let window = Submenu::with_items(
            app,
            "Window",
            true,
            &[
                &PredefinedMenuItem::minimize(app, None)?,
                &PredefinedMenuItem::maximize(app, None)?,
                &PredefinedMenuItem::separator(app)?,
                &PredefinedMenuItem::fullscreen(app, None)?,
            ],
        )?;
        Menu::with_items(app, &[&app_menu, &edit, &window])
    }

    pub fn on_menu_event(app: &AppHandle, event: MenuEvent) {
        if event.id() == QUIT {
            match app.get_webview_window("main") {
                Some(w) => {
                    let _ = w.close();
                }
                None => app.exit(0),
            }
        }
    }
}
