use base64::{Engine, engine::general_purpose::STANDARD};
use orbit_card::{
    model::{EXAMPLE, Progress},
    render::{self, OUTPUT, PREVIEW},
    storage,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
};
use tauri::{
    Emitter, Manager, State, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    webview::NewWindowResponse, window::Color,
};
use tauri_plugin_dialog::DialogExt;

struct Editor {
    draft: PathBuf,
    previews: mpsc::Sender<(u64, Progress)>,
}

#[tauri::command]
fn initialize(editor: State<'_, Editor>) -> Value {
    let mut warning = None;
    let current = if editor.draft.exists() {
        storage::read(&editor.draft).unwrap_or_else(|err| {
            warning = Some(format!("Could not read your last draft. {err}"));
            Progress::default()
        })
    } else {
        Progress::default()
    };
    let art = &*orbit_card::ART;
    #[cfg(target_os = "macos")]
    if !art.folder.as_os_str().is_empty()
        && let Err(err) = fs::create_dir_all(&art.folder)
    {
        warning.get_or_insert_with(|| format!("Could not create the artwork folder. {err}"));
    }
    json!({
        "type": "initial",
        "current": current,
        "example": &*EXAMPLE,
        "catalog": &*orbit_card::CATALOG,
        "baseWidth": render::BASE,
        "blank": Progress::default(),
        "warning": warning,
        "art": {
            "images": art.thumbnails(),
            "custom": art.custom,
            "skipped": art.skipped,
            "folder": art.folder.to_string_lossy()
        },
        "macOS": cfg!(target_os = "macos")
    })
}

#[tauri::command]
fn edit(
    editor: State<'_, Editor>,
    id: u64,
    data: Progress,
    persist: bool,
    sample: bool,
) -> Result<Value, String> {
    if let Err(message) = data.validate() {
        return Ok(json!({"type": "invalid", "id": id, "message": message}));
    }
    let error = if persist {
        storage::save_data(&editor.draft, &data).err()
    } else {
        None
    };
    let totals = data.calculated_totals();
    // An empty draft shows the example without saving the example's numbers.
    let preview = if sample { EXAMPLE.clone() } else { data };
    editor
        .previews
        .send((id, preview))
        .map_err(|_| "Preview unavailable. Please reopen Orbit Card.")?;
    Ok(json!({"type": "status", "id": id, "error": error, "totals": totals}))
}

fn render_previews(window: WebviewWindow, queue: mpsc::Receiver<(u64, Progress)>) {
    while let Ok(first) = queue.recv() {
        // Discard obsolete frames while keeping every validated draft.
        let (id, data) = queue.try_iter().last().unwrap_or(first);
        let event = match render::card(&data, PREVIEW) {
            Ok(img) => json!({"type": "preview", "id": id, "src": STANDARD.encode(&img.png),
                "sections": img.sections, "width": OUTPUT, "height": img.height * (OUTPUT / PREVIEW)}),
            Err(message) => json!({"type": "invalid", "id": id, "message": message}),
        };
        if window.emit("preview", event).is_err() {
            break;
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum FileAction {
    Open,
    Save,
    Export,
}

impl FileAction {
    fn options(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Open => ("Open progress", "Orbit Card data", "json"),
            Self::Save => ("Save progress", "Orbit Card data", "json"),
            Self::Export => ("Export PNG", "PNG image", "png"),
        }
    }

    fn perform(self, path: &Path, data: &Progress) -> Result<Value, String> {
        let message = match self {
            Self::Open => return Ok(json!({"type": "open","data": storage::read(path)?})),
            Self::Save => {
                storage::save_data(path, data)?;
                "Progress saved"
            }
            Self::Export => {
                storage::export_png(path, data)?;
                "PNG exported"
            }
        };
        Ok(json!({"type":"success", "message":message, "path":path.to_string_lossy()}))
    }
}

// Only a native dialog can supply a path. The webview has no filesystem access.
#[tauri::command]
async fn file(window: WebviewWindow, action: FileAction, data: Progress) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (title, label, ext) = action.options();
        let dialog = window.dialog().file().set_parent(&window).set_title(title);
        // GTK's filename patterns are case-sensitive.
        let dialog = if cfg!(target_os = "linux") {
            dialog.add_filter(label, &[ext, &ext.to_ascii_uppercase()])
        } else {
            dialog.add_filter(label, &[ext])
        };
        let choice = match action {
            FileAction::Open => dialog.blocking_pick_file(),
            FileAction::Save | FileAction::Export => {
                data.validate()?;
                let level = data.level.trim();
                let stem = if level.is_empty() {
                    "Cell-to-Singularity".into()
                } else {
                    format!("Cell-to-Singularity-Lv{level}")
                };
                dialog
                    .set_file_name(format!("{stem}.{ext}"))
                    .blocking_save_file()
            }
        };
        let Some(choice) = choice else {
            return Ok(json!({"type": "cancel"}));
        };
        let path = choice.into_path().map_err(|e| e.to_string())?;
        action.perform(&path, &data)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(test))]
fn data_root(app: &tauri::App) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let portable = orbit_card::portable_dir(exe.parent().ok_or("Cannot locate Orbit Card.")?)
        .join("OrbitCardData");
    if portable.is_dir() {
        return Ok(portable);
    }
    Ok(app.path().local_data_dir()?.join("OrbitCard"))
}

#[cfg(not(test))]
pub fn launch() -> Result<(), String> {
    let app = desktop().map_err(|e| format!("Could not open the editor. {e}"))?;
    app.run(|_, _| {});
    Ok(())
}

#[cfg(target_os = "macos")]
fn menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, SubmenuBuilder};
    let application = SubmenuBuilder::new(app, "Orbit Card")
        .hide_with_text("Hide Orbit Card")
        .quit_with_text("Quit Orbit Card")
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .close_window_with_text("Close")
        .build()?;
    Menu::with_items(app, &[&application, &edit, &window])
}

fn desktop(#[cfg(test)] root: &Path) -> Result<tauri::App, Box<dyn std::error::Error>> {
    #[cfg(target_os = "linux")]
    gtk::init().map_err(|_| "Cannot open a GTK display. Start an X11 or Wayland session, or use --render for a headless export.")?;
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu);
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            initialize,
            edit,
            file,
            #[cfg(test)]
            tests::finish_test
        ])
        .build(tauri::generate_context!())?;

    #[cfg(not(test))]
    let root = {
        let path = data_root(&app)?;
        fs::create_dir_all(&path)?;
        path
    };
    let (previews, queue) = mpsc::channel();
    app.manage(Editor {
        draft: root.join("draft.json"),
        previews,
    });

    let builder = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default())
        .title("Orbit Card  •  Cell to Singularity")
        .min_inner_size(800., 520.)
        .maximized(!cfg!(test))
        .theme(Some(Theme::Dark))
        .background_color(Color(13, 17, 29, 255))
        .data_directory(root.join("WebView"))
        .on_navigation(|url| {
            matches!(
                (url.scheme(), url.host_str()),
                ("tauri", Some("localhost")) | ("http", Some("tauri.localhost"))
            )
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .visible(!cfg!(test));
    #[cfg(test)]
    let builder = builder.initialization_script(tests::SCRIPT);
    let window = builder.build()?;
    #[cfg(all(test, target_os = "linux"))]
    tests::check_display(&window);
    std::thread::spawn(move || render_previews(window, queue));
    Ok(app)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(super) const SCRIPT: &str = include_str!("editor_test.js");

    #[cfg(target_os = "linux")]
    pub(super) fn check_display(window: &WebviewWindow) {
        use gtk::prelude::*;
        let display = window.gtk_window().unwrap().display().type_();
        eprintln!("GTK display: {}", display.name());
        match std::env::var("GDK_BACKEND").as_deref() {
            Ok("wayland") => assert_eq!(display.name(), "GdkWaylandDisplay"),
            Ok("x11") => assert_eq!(display.name(), "GdkX11Display"),
            _ => {}
        }
        // A hidden GTK window does not receive a layout pass from the compositor.
        let container = window.default_vbox().unwrap();
        container.show_all();
        container.size_allocate(&gtk::Allocation::new(0, 0, 1100, 760));
    }

    #[tauri::command]
    pub(super) fn finish_test(result: String, reports: State<'_, mpsc::Sender<String>>) {
        let _ = reports.send(result);
    }

    pub(crate) fn webview_roundtrip() {
        println!("Running the Orbit Card editor test");
        let folder = tempfile::tempdir().unwrap();
        let draft = folder.path().join("draft.json");
        let app = desktop(folder.path()).unwrap();
        let (reports, receiver) = mpsc::channel::<String>();
        app.manage(reports);
        let handle = app.handle().clone();
        let test = std::thread::spawn(move || {
            let result = receiver
                .recv_timeout(std::time::Duration::from_secs(40))
                .unwrap_or_else(|_| "Timed out waiting for the editor".into());
            handle.exit(0);
            result
        });
        app.run_return(|_, _| {});
        assert_eq!(test.join().unwrap(), "ok");
        let loaded = storage::read(&draft).unwrap();
        assert_eq!(loaded.level, "95");
        assert_eq!(loaded.player, "繁體中文");
        assert_eq!(loaded.knowledge, "3.40e503");
        assert_eq!(loaded.event_badges, "217");
        assert_eq!(loaded.display_totals().unwrap().idea, "×4.25");
        assert_eq!(loaded.modules, ["Beta", "Lambda"]);
        assert_eq!(loaded.logits, ["Bacteriophage", "Capybara", "Giant Squid"]);
        assert_eq!(loaded.upgrades[0].multiplier, "1.55");
        let saved = folder.path().join("progress.json");
        FileAction::Save.perform(&saved, &loaded).unwrap();
        let opened = FileAction::Open
            .perform(&saved, &Progress::default())
            .unwrap();
        assert_eq!(opened["data"], json!(loaded));
        let file = folder.path().join("progress.png");
        FileAction::Export.perform(&file, &loaded).unwrap();
        let expected = render::card(&loaded, OUTPUT).unwrap();
        assert_eq!(fs::read(file).unwrap(), expected.png);
        println!("Editor test passed");
    }
}
