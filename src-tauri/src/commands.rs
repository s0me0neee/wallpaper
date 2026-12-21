use crate::{
    config, hook, scanner, test, thumbnail,
    types::{ImageEntry, LoadDone, SortBy},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use rayon::prelude::*;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Mutex,
    },
};
use tauri::{Emitter, Runtime, State};

/// Makes WKWebView (not a form control) the first responder so hjkl/arrow keys
/// work immediately without clicking the grid first.
#[tauri::command]
pub fn focus_window<R: Runtime>(
    _app: tauri::AppHandle<R>,
    window: tauri::WebviewWindow<R>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        window
            .with_webview(|webview| unsafe {
                use cocoa::base::{id, nil};
                #[allow(unused_imports)]
                use objc::{msg_send, sel, sel_impl};
                let ns_window: id = webview.ns_window() as id;
                let wkwebview: id = webview.inner() as id;
                if let Some(cls) = objc::runtime::Class::get("NSApplication") {
                    let ns_app: id = objc::msg_send![cls, sharedApplication];
                    let _: () =
                        objc::msg_send![ns_app, activateIgnoringOtherApps: cocoa::base::YES];
                }
                let _: () = objc::msg_send![ns_window, makeKeyAndOrderFront: nil];
                let _: () = objc::msg_send![ns_window, makeFirstResponder: wkwebview];
            })
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

// The newest load's id; older workers notice the change and stop emitting.
static ACTIVE_LOAD: AtomicU64 = AtomicU64::new(0);

// Async so the directory scan runs off the main thread and never freezes the window.
#[tauri::command]
pub async fn start_load_images(
    dir: Option<String>,
    sort_by: Option<SortBy>,
    load_id: u64,
    app: tauri::AppHandle,
    state: State<'_, Mutex<config::Setting>>,
) -> Result<String, String> {
    ACTIVE_LOAD.store(load_id, Ordering::SeqCst);
    let is_current = move || ACTIVE_LOAD.load(Ordering::Relaxed) == load_id;

    let dir_path: PathBuf = match dir {
        Some(d) => PathBuf::from(d),
        None => {
            dirs::picture_dir().ok_or_else(|| "Could not find pictures directory".to_string())?
        }
    };
    let recursive = state.lock().unwrap().subdir;

    log::info!("Scanning: {} (subdir={recursive})", dir_path.display());

    let entries = scanner::scan(&dir_path, sort_by.unwrap_or_default(), recursive)?;
    let total = entries.len();
    log::info!("Found {} image(s)", total);

    let threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(2, 8))
        .unwrap_or(4);

    std::thread::spawn(move || {
        let pool = match rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
            Ok(p) => p,
            Err(e) => {
                log::error!("failed to build thread pool: {e}");
                app.emit(
                    "load-done",
                    LoadDone {
                        load_id,
                        loaded: 0,
                        skipped: total,
                    },
                )
                .ok();
                return;
            }
        };

        let loaded = AtomicUsize::new(0);
        let skipped = AtomicUsize::new(0);

        pool.install(|| {
            entries.par_iter().enumerate().for_each(|(index, entry)| {
                if !is_current() {
                    return;
                }
                let name = entry
                    .path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();

                match thumbnail::get(&entry.path) {
                    Some(buf) => {
                        let n = loaded.fetch_add(1, Ordering::Relaxed) + 1;
                        log::debug!("[{n}/{total}] {name}");
                        app.emit(
                            "thumbnail",
                            ImageEntry {
                                load_id,
                                index,
                                path: entry.path.to_string_lossy().into_owned(),
                                thumbnail: format!(
                                    "data:image/jpeg;base64,{}",
                                    STANDARD.encode(&buf)
                                ),
                                modified: entry.modified,
                                size: entry.size,
                            },
                        )
                        .ok();
                    }
                    None => {
                        skipped.fetch_add(1, Ordering::Relaxed);
                        log::warn!("Skipped: {name}");
                    }
                }
            });
        });

        let n_loaded = loaded.load(Ordering::Relaxed);
        let n_skipped = skipped.load(Ordering::Relaxed);
        if !is_current() {
            log::info!("Load superseded after {n_loaded}/{total}");
            return;
        }
        log::info!("Done — {n_loaded} loaded, {n_skipped} skipped");
        app.emit(
            "load-done",
            LoadDone {
                load_id,
                loaded: n_loaded,
                skipped: n_skipped,
            },
        )
        .ok();
    });

    Ok(dir_path.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn get_startup_dir() -> Option<String> {
    test::startup_dir().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn get_config(state: State<Mutex<config::Setting>>) -> config::Setting {
    state.lock().unwrap().clone()
}

/// Updates the in-memory config. The Lua config file is user-managed and is not
/// written back; changes made here persist only for the current session.
#[tauri::command]
pub fn save_config(
    setting: config::Setting,
    state: State<Mutex<config::Setting>>,
) -> Result<(), String> {
    *state.lock().unwrap() = setting;
    Ok(())
}

// Bumped per pick; a pick still waiting on SET_LOCK behind a newer one is dropped.
static LATEST_PICK: AtomicU64 = AtomicU64::new(0);
static SET_LOCK: Mutex<()> = Mutex::new(());

// Async because `wp::set_from_path` shells out (osascript on macOS) and would block the UI.
#[tauri::command]
pub async fn set_wallpaper(
    path: String,
    app: tauri::AppHandle,
    state: State<'_, Mutex<config::Setting>>,
) -> Result<(), String> {
    let skip = state.lock().unwrap().skip_set_wallpaper;
    let id = LATEST_PICK.fetch_add(1, Ordering::SeqCst) + 1;

    let applied = tauri::async_runtime::spawn_blocking(move || {
        let _guard = SET_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        if LATEST_PICK.load(Ordering::SeqCst) != id {
            log::info!("skipped \"{path}\" — a newer wallpaper was picked");
            return Ok(None);
        }
        if skip {
            log::info!("skip_set_wallpaper=true — skipping wp::set_from_path");
        } else {
            wp::set_from_path(&path).map_err(|e| e.to_string())?;
        }
        Ok::<_, String>(Some(path))
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Some(path) = applied {
        hook::spawn_post_command(app, path);
    }
    Ok(())
}
