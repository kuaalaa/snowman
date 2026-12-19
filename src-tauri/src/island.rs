use crate::{message, Reply};
use tauri::{AppHandle, Manager, WebviewWindow};

#[cfg(target_os = "linux")]
mod layer {
    use super::*;
    use gtk::{glib::object::ObjectType, prelude::*};
    use serde_json::Value;
    use std::{
        process::Command,
        sync::atomic::{AtomicBool, Ordering},
        thread,
        time::Duration,
    };

    static EXPANDED: AtomicBool = AtomicBool::new(false);

    #[link(name = "gtk-layer-shell")]
    extern "C" {
        fn gtk_layer_is_supported() -> i32;
        fn gtk_layer_init_for_window(window: *mut gtk::ffi::GtkWindow);
        fn gtk_layer_set_namespace(window: *mut gtk::ffi::GtkWindow, name: *const std::ffi::c_char);
        fn gtk_layer_set_layer(window: *mut gtk::ffi::GtkWindow, layer: i32);
        fn gtk_layer_set_anchor(window: *mut gtk::ffi::GtkWindow, edge: i32, anchored: i32);
        fn gtk_layer_set_margin(window: *mut gtk::ffi::GtkWindow, edge: i32, margin: i32);
        fn gtk_layer_set_keyboard_mode(window: *mut gtk::ffi::GtkWindow, mode: i32);
        fn gtk_layer_set_monitor(window: *mut gtk::ffi::GtkWindow, monitor: *mut std::ffi::c_void);
        fn gtk_layer_get_monitor(window: *mut gtk::ffi::GtkWindow) -> *mut std::ffi::c_void;
    }

    #[derive(Clone, Debug, PartialEq)]
    struct MonitorInfo {
        name: String,
        make: String,
        model: String,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        scale: f64,
    }

    fn hypr_json(args: &[&str]) -> Option<Value> {
        let output = Command::new("hyprctl").args(args).output().ok()?;
        if !output.status.success() {
            return None;
        }
        serde_json::from_slice(&output.stdout).ok()
    }

    fn parse_monitor(value: &Value) -> Option<MonitorInfo> {
        Some(MonitorInfo {
            name: value["name"].as_str()?.to_owned(),
            make: value["make"].as_str().unwrap_or("").to_owned(),
            model: value["model"].as_str().unwrap_or("").to_owned(),
            x: value["x"].as_i64()? as i32,
            y: value["y"].as_i64()? as i32,
            width: value["width"].as_i64()? as i32,
            height: value["height"].as_i64()? as i32,
            scale: value["scale"].as_f64().unwrap_or(1.0),
        })
    }

    fn active_monitor() -> Option<MonitorInfo> {
        if let Some(Value::Array(monitors)) = hypr_json(&["-j", "monitors"]) {
            if let Some(focused) = monitors
                .iter()
                .find(|monitor| monitor["focused"].as_bool() == Some(true))
                .and_then(parse_monitor)
            {
                return Some(focused);
            }
            if let Some(name) = hypr_json(&["-j", "activeworkspace"])
                .and_then(|value| value["monitor"].as_str().map(str::to_owned))
            {
                if let Some(found) = monitors
                    .iter()
                    .find(|monitor| monitor["name"].as_str() == Some(name.as_str()))
                    .and_then(parse_monitor)
                {
                    return Some(found);
                }
            }
            if let Some(cursor) = hypr_json(&["-j", "cursorpos"]) {
                let x = cursor["x"].as_i64().unwrap_or(0) as i32;
                let y = cursor["y"].as_i64().unwrap_or(0) as i32;
                if let Some(found) = monitors
                    .iter()
                    .filter_map(parse_monitor)
                    .find(|monitor| {
                        x >= monitor.x
                            && y >= monitor.y
                            && x < monitor.x + monitor.width
                            && y < monitor.y + monitor.height
                    })
                {
                    return Some(found);
                }
            }
        }
        None
    }

    fn choose_monitor(
        display: &gtk::gdk::Display,
        info: Option<&MonitorInfo>,
    ) -> Option<gtk::gdk::Monitor> {
        let count = display.n_monitors();
        let monitors: Vec<gtk::gdk::Monitor> =
            (0..count).filter_map(|index| display.monitor(index)).collect();
        if monitors.is_empty() {
            return display.primary_monitor();
        }
        let Some(info) = info else {
            return display.primary_monitor().or_else(|| monitors.into_iter().next());
        };
        // Hyprland names outputs DP-1/HDMI-A-1 while GDK exposes EDID make/model.
        if let Some(found) = monitors
            .iter()
            .find(|monitor| monitor.model().as_deref() == Some(info.name.as_str()))
        {
            return Some(found.clone());
        }
        let model_matches: Vec<&gtk::gdk::Monitor> = monitors
            .iter()
            .filter(|monitor| {
                info.model.is_empty()
                    || monitor.model().as_deref() == Some(info.model.as_str())
            })
            .filter(|monitor| {
                info.make.is_empty()
                    || monitor.manufacturer().as_deref() == Some(info.make.as_str())
            })
            .collect();
        if model_matches.len() == 1 {
            return Some(model_matches[0].clone());
        }
        if let Some(found) = monitors.iter().find(|monitor| {
            let geometry = monitor.geometry();
            let scale = info.scale.max(0.5);
            geometry.x() == (info.x as f64 / scale).round() as i32
                && geometry.y() == (info.y as f64 / scale).round() as i32
                && (geometry.width() as f64 - info.width as f64 / scale).abs() <= 2.0
                && (geometry.height() as f64 - info.height as f64 / scale).abs() <= 2.0
        }) {
            return Some(found.clone());
        }
        let scale = info.scale.max(0.5);
        let center_x = info.x as f64 / scale + info.width as f64 / (2.0 * scale);
        let center_y = info.y as f64 / scale + info.height as f64 / (2.0 * scale);
        monitors.into_iter().min_by_key(|monitor| {
            let geometry = monitor.geometry();
            let mx = geometry.x() as f64 + geometry.width() as f64 / 2.0;
            let my = geometry.y() as f64 + geometry.height() as f64 / 2.0;
            let dx = mx - center_x;
            let dy = my - center_y;
            (dx * dx + dy * dy) as i64
        })
    }

    fn apply_monitor(window: &gtk::ApplicationWindow, monitor: Option<gtk::gdk::Monitor>) -> i32 {
        let Some(monitor) = monitor else {
            return 1920;
        };
        let width = monitor.geometry().width();
        let ptr = window.as_ptr().cast::<gtk::ffi::GtkWindow>();
        let target = monitor.as_ptr().cast::<std::ffi::c_void>();
        unsafe {
            if gtk_layer_get_monitor(ptr) != target {
                gtk_layer_set_monitor(ptr, target);
            }
        }
        width
    }

    pub fn configure(view: &WebviewWindow, expanded: bool, init: bool) -> Reply<()> {
        let window = view.gtk_window().map_err(message)?;
        if init {
            if window.is_realized() || unsafe { gtk_layer_is_supported() } == 0 {
                return Err(
                    "Dynamic Island requires a Wayland desktop with layer shell support.".into(),
                );
            }
            let ptr = window.as_ptr().cast::<gtk::ffi::GtkWindow>();
            // GTK owns this hidden window throughout these main-thread calls.
            // TOP, unlike OVERLAY, yields to fullscreen windows on Hyprland.
            unsafe {
                gtk_layer_init_for_window(ptr);
                gtk_layer_set_namespace(ptr, c"snowman-island".as_ptr());
                gtk_layer_set_layer(ptr, 2);
                gtk_layer_set_anchor(ptr, 2, 1);
                gtk_layer_set_margin(ptr, 2, 8);
                gtk_layer_set_keyboard_mode(ptr, 2); // on demand
            }
        }
        EXPANDED.store(expanded, Ordering::Relaxed);
        let info = active_monitor();
        let monitor = choose_monitor(&window.display(), info.as_ref());
        let monitor_width = apply_monitor(&window, monitor);
        let (mut width, height) = if expanded { (412, 448) } else { (168, 40) };
        if expanded {
            width = width.min(monitor_width.saturating_sub(16).max(240));
        }
        window.set_default_size(width, height);
        window.set_size_request(width, height);
        window.resize(width, height);
        if init {
            window.show_all();
        }
        Ok(())
    }

    pub fn sync_monitor(view: &WebviewWindow) -> Reply<()> {
        let window = view.gtk_window().map_err(message)?;
        let info = active_monitor();
        let monitor = choose_monitor(&window.display(), info.as_ref());
        let monitor_width = apply_monitor(&window, monitor);
        let expanded = EXPANDED.load(Ordering::Relaxed);
        let (mut width, height) = if expanded { (412, 448) } else { (168, 40) };
        if expanded {
            width = width.min(monitor_width.saturating_sub(16).max(240));
        }
        window.set_default_size(width, height);
        window.set_size_request(width, height);
        window.resize(width, height);
        Ok(())
    }

    pub fn watch(app: AppHandle) {
        let _ = thread::Builder::new()
            .name("snowman-island-monitor".into())
            .spawn(move || {
                let mut last = String::new();
                loop {
                    if app.get_webview_window("island").is_none() {
                        break;
                    }
                    let key = active_monitor()
                        .map(|monitor| {
                            format!(
                                "{}:{}:{}:{}x{}",
                                monitor.name, monitor.x, monitor.y, monitor.width, monitor.height
                            )
                        })
                        .unwrap_or_default();
                    if !key.is_empty() && key != last {
                        last = key;
                        let handle = app.clone();
                        let _ = app.run_on_main_thread(move || {
                            if let Some(view) = handle.get_webview_window("island") {
                                let _ = sync_monitor(&view);
                            }
                        });
                    }
                    thread::sleep(Duration::from_millis(400));
                }
            });
    }
}
#[cfg(not(target_os = "linux"))]
mod layer {
    use super::*;
    pub fn configure(_: &WebviewWindow, _: bool, _: bool) -> Reply<()> {
        Err("Dynamic Island requires Wayland layer shell.".into())
    }
}

async fn configure(view: WebviewWindow, expanded: bool, init: bool) -> Reply<()> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let app = view.app_handle().clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(layer::configure(&view, expanded, init));
    })
    .map_err(message)?;
    rx.await.map_err(message)?
}

#[tauri::command]
pub async fn set_island(app: AppHandle, enabled: bool) -> Reply<()> {
    if let Some(view) = app.get_webview_window("island") {
        if !enabled {
            view.destroy().map_err(message)?;
        }
        return Ok(());
    }
    if !enabled {
        return Ok(());
    }
    let view = tauri::WebviewWindowBuilder::new(
        &app,
        "island",
        tauri::WebviewUrl::App("index.html#island".into()),
    )
    .title("Snowman Island")
    .visible(false)
    .decorations(false)
    .transparent(true)
    .skip_taskbar(true)
    .inner_size(168., 40.)
    .disable_drag_drop_handler()
    .build()
    .map_err(message)?;
    if let Err(error) = configure(view.clone(), false, true).await {
        let _ = view.destroy();
        return Err(error);
    }
    #[cfg(target_os = "linux")]
    layer::watch(app);
    Ok(())
}

#[tauri::command]
pub async fn resize_island(window: WebviewWindow, expanded: bool) -> Reply<()> {
    if window.label() != "island" {
        return Err("Invalid window".into());
    }
    configure(window, expanded, false).await
}

#[tauri::command]
pub fn workspace_command(window: WebviewWindow, name: String, arg: String) -> Reply<()> {
    use tauri::Emitter;
    if window.label() != "island" {
        return Err("Invalid window".into());
    }
    let main = window
        .get_webview_window("main")
        .ok_or("Snowman is closed")?;
    if name != "snow" && !(name == "theme" && !arg.is_empty()) {
        crate::background::show_workspace(window.app_handle().clone())?;
    }
    main.emit("island-command", (name, arg)).map_err(message)
}

#[tauri::command]
pub fn island_chat_action(window: WebviewWindow, action: String, payload: serde_json::Value) -> Reply<()> {
    use tauri::Emitter;
    if window.label() != "island" {
        return Err("Invalid window".into());
    }
    let main = window
        .get_webview_window("main")
        .ok_or("Snowman is closed")?;
    main.emit("island-chat-action", (action, payload))
        .map_err(message)
}

#[tauri::command]
pub fn island_sync(window: WebviewWindow, event: String, payload: serde_json::Value) -> Reply<()> {
    use tauri::Emitter;
    if window.label() != "main" {
        return Err("Invalid window".into());
    }
    if event != "chat-sync" && event != "chat-progress" {
        return Err("Invalid sync event".into());
    }
    window.app_handle().emit(&event, payload).map_err(message)
}
