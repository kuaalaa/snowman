use crate::{message, Reply};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{menu::MenuBuilder, tray::TrayIconBuilder, AppHandle, Manager};

#[derive(Default)]
pub struct Background(AtomicBool);

impl Background {
    pub fn enabled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[tauri::command]
pub fn show_workspace(app: AppHandle) -> Reply<()> {
    let main = app.get_webview_window("main").ok_or("Snowman is closed")?;
    main.show().map_err(message)?;
    main.unminimize().map_err(message)?;
    main.set_focus().map_err(message)
}

#[tauri::command]
pub fn set_background(app: AppHandle, enabled: bool) -> Reply<()> {
    let state = app.state::<Background>();
    if enabled && app.tray_by_id("background").is_none() {
        let menu = MenuBuilder::new(&app)
            .text("restore", "Show Snowman")
            .separator()
            .text("quit", "Quit Snowman")
            .build()
            .map_err(message)?;
        TrayIconBuilder::with_id("background")
            .icon(
                app.default_window_icon()
                    .ok_or("Missing Snowman icon")?
                    .clone(),
            )
            .tooltip("Snowman")
            .menu(&menu)
            .build(&app)
            .map_err(message)?;
    }
    state.0.store(enabled, Ordering::Relaxed);
    if !enabled {
        app.remove_tray_by_id("background");
    }
    Ok(())
}

#[tauri::command]
pub fn quit_snowman(app: AppHandle) {
    app.exit(0);
}

// A second launch activates the existing workspace, including on desktops
// without a tray host. No polling or message parsing is needed.
#[cfg(target_os = "linux")]
pub fn listen(app: AppHandle, directory: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, FileTypeExt};
    use std::{
        fs::File,
        os::unix::net::{UnixListener, UnixStream},
    };
    let directory = directory.join("runtime");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&directory)?;
    let path = directory.join("activate.sock");
    let lock = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("instance.lock"))?;
    match lock.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => {
            for _ in 0..20 {
                if UnixStream::connect(&path).is_ok() {
                    std::process::exit(0);
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            return Err(std::io::Error::other("Snowman is already running"));
        }
        Err(std::fs::TryLockError::Error(e)) => return Err(e),
        Ok(()) => {}
    }
    if path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_socket())
    {
        std::fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    std::thread::Builder::new()
        .name("snowman-activate".into())
        .spawn(move || {
            let _lock = lock;
            while let Ok((stream, _)) = listener.accept() {
                drop(stream);
                let _ = show_workspace(app.clone());
            }
        })?;
    Ok(())
}
