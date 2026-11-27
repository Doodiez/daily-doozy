// Daily Doozy: a desktop widget that tracks which gacha games you've played today.
#![windows_subsystem = "windows"]

mod system;
mod win32;

use serde::Serialize;
use serde_json::{json, Map, Value};
use std::sync::Mutex;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Theme, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};
use windows::Win32::Foundation::HWND;

const TRAY_PNG: &[u8] = include_bytes!("../icons/32x32.png");
const APP_ICON_PNG: &[u8] = include_bytes!("../icons/256x256.png");

/* ---------- settings ---------- */

struct Settings {
    pinned: bool,   // float above every window; otherwise stuck to the desktop
    locked: bool,   // position and size locked
    opacity: u32,   // panel background, %
    theme: String,  // "system" | "dark" | "light"
    remind: u32,    // minutes before reset to remind; 0 = off
    editing: bool,  // game editor open: allow the widget in front so you can type
}
struct AppState(Mutex<Settings>);

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct UiState {
    pinned: bool,
    locked: bool,
    opacity: u32,
    theme: String,
    remind_before: u32,
}

/* ---------- data file (shared with the old Electron version) ---------- */

fn data_file() -> std::path::PathBuf {
    system::data_dir().join("data.json")
}

fn read_data() -> Value {
    std::fs::read_to_string(data_file())
        .ok()
        .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or(Value::Null)
}

fn write_data(v: &Value) {
    let _ = std::fs::create_dir_all(system::data_dir());
    if let Ok(s) = serde_json::to_string_pretty(v) {
        let _ = std::fs::write(data_file(), s);
    }
}

fn as_object(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/* ---------- window helpers ---------- */

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn hwnd_of(win: &WebviewWindow) -> Option<HWND> {
    win.hwnd().ok().map(|h| HWND(h.0))
}

fn effective_theme(app: &AppHandle, s: &Settings) -> String {
    if s.theme != "system" {
        return s.theme.clone();
    }
    match main_window(app).and_then(|w| w.theme().ok()) {
        Some(Theme::Light) => "light".into(),
        _ => "dark".into(),
    }
}

fn ui_state(app: &AppHandle) -> UiState {
    let st = app.state::<AppState>();
    let s = st.0.lock().unwrap();
    UiState {
        pinned: s.pinned,
        locked: s.locked,
        opacity: s.opacity,
        theme: effective_theme(app, &s),
        remind_before: s.remind,
    }
}

fn send_state(app: &AppHandle) {
    let _ = app.emit("state", ui_state(app));
}

fn save_window_state(app: &AppHandle) {
    let Some(win) = main_window(app) else { return };
    let sf = win.scale_factor().unwrap_or(1.0);
    let (Ok(pos), Ok(size)) = (win.outer_position(), win.inner_size()) else { return };
    let (pos, size) = (pos.to_logical::<f64>(sf), size.to_logical::<f64>(sf));
    let st = app.state::<AppState>();
    let s = st.0.lock().unwrap();
    let mut d = as_object(read_data());
    d.insert(
        "window".into(),
        json!({
            "x": pos.x.round(), "y": pos.y.round(), "width": size.width.round(), "height": size.height.round(),
            "pinned": s.pinned, "locked": s.locked, "opacity": s.opacity, "theme": s.theme,
            "remindBefore": s.remind, "startupSet": true
        }),
    );
    write_data(&Value::Object(d));
}

/// Desktop mode attaches the widget to the desktop; "always on top" floats it.
fn apply_mode(app: &AppHandle) {
    let Some(win) = main_window(app) else { return };
    let pinned = app.state::<AppState>().0.lock().unwrap().pinned;
    let _ = win.set_always_on_top(pinned);
    if let Some(h) = hwnd_of(&win) {
        if pinned { win32::detach_from_desktop(h) } else { win32::attach_to_desktop(h) }
    }
    send_state(app);
}

fn show_widget(app: &AppHandle) {
    if let Some(win) = main_window(app) {
        let _ = win.show();
        apply_mode(app);
    }
}

fn toggle_widget(app: &AppHandle) {
    if let Some(win) = main_window(app) {
        if win.is_visible().unwrap_or(false) { let _ = win.hide(); } else { show_widget(app); }
    }
}

fn open_editor(app: &AppHandle) {
    app.state::<AppState>().0.lock().unwrap().editing = true;
    if let Some(win) = main_window(app) {
        let _ = win.show();
        let _ = win.set_focus();
    }
    let _ = app.emit("open-settings", ());
}

/* ---------- tray menu ---------- */

const BACKGROUNDS: [(u32, &str); 6] = [(0, "Transparent"), (15, "15%"), (30, "30%"), (50, "50%"), (75, "75%"), (90, "90%")];
const THEMES: [(&str, &str); 3] = [("system", "Match Windows"), ("dark", "Dark"), ("light", "Light")];
const REMINDERS: [(u32, &str); 7] = [
    (0, "Off"), (15, "15 min before reset"), (30, "30 min before reset"), (60, "1 hour before reset"),
    (120, "2 hours before reset"), (180, "3 hours before reset"), (360, "6 hours before reset"),
];

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let st = app.state::<AppState>();
    let s = st.0.lock().unwrap();
    let check = |id: String, text: &str, on: bool| CheckMenuItem::with_id(app, id, text, true, on, None::<&str>);
    fn refs(v: &[CheckMenuItem<Wry>]) -> Vec<&dyn IsMenuItem<Wry>> {
        v.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect()
    }

    let bg: Vec<_> = BACKGROUNDS.iter().map(|(v, t)| check(format!("bg:{v}"), t, s.opacity == *v)).collect::<Result<_, _>>()?;
    let themes: Vec<_> = THEMES.iter().map(|(v, t)| check(format!("theme:{v}"), t, s.theme == *v)).collect::<Result<_, _>>()?;
    let mut remind_items: Vec<Box<dyn IsMenuItem<Wry>>> = Vec::new();
    for (v, t) in REMINDERS {
        remind_items.push(Box::new(check(format!("remind:{v}"), t, s.remind == v)?));
    }
    remind_items.push(Box::new(PredefinedMenuItem::separator(app)?));
    remind_items.push(Box::new(MenuItem::with_id(app, "test-remind", "Send a test reminder", true, None::<&str>)?));
    let remind_refs: Vec<&dyn IsMenuItem<Wry>> = remind_items.iter().map(|b| b.as_ref()).collect();

    let sep = || PredefinedMenuItem::separator(app);
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "toggle", "Show / Hide", true, None::<&str>)?,
            &MenuItem::with_id(app, "edit", "Edit games…", true, None::<&str>)?,
            &sep()?,
            &Submenu::with_items(app, "Background", true, &refs(&bg))?,
            &Submenu::with_items(app, "Theme", true, &refs(&themes))?,
            &Submenu::with_items(app, "Remind me", true, &remind_refs)?,
            &sep()?,
            &check("mode:desktop".into(), "Stick to desktop", !s.pinned)?,
            &check("mode:top".into(), "Always on top", s.pinned)?,
            &check("lock".into(), "Lock position", s.locked)?,
            &sep()?,
            &check("startup".into(), "Start with Windows", system::startup_enabled())?,
            &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?,
        ],
    )
}

fn refresh_menu(app: &AppHandle) {
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main"), build_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

fn on_menu(app: &AppHandle, id: &str) {
    {
        let st = app.state::<AppState>();
        let mut s = st.0.lock().unwrap();
        match id.split_once(':') {
            Some(("bg", v)) => s.opacity = v.parse().unwrap_or(s.opacity),
            Some(("theme", v)) => s.theme = v.to_string(),
            Some(("remind", v)) => s.remind = v.parse().unwrap_or(0),
            Some(("mode", v)) => s.pinned = v == "top",
            _ => {}
        }
        if id == "lock" {
            s.locked = !s.locked;
            if let Some(win) = main_window(app) {
                let _ = win.set_resizable(!s.locked);
            }
        }
    }
    match id {
        "toggle" => toggle_widget(app),
        "edit" => open_editor(app),
        "startup" => system::set_startup(!system::startup_enabled()),
        "test-remind" => {
            system::show_toast("Daily Doozy", "Reminders are working. You'll get one like this for unfinished games.", "");
        }
        "quit" => {
            save_window_state(app);
            app.exit(0);
            return;
        }
        _ if id.starts_with("mode:") => apply_mode(app),
        _ => send_state(app),
    }
    save_window_state(app);
    refresh_menu(app);
}

/* ---------- commands called by the widget page ---------- */

#[tauri::command]
fn load_data() -> Value {
    read_data()
}

#[tauri::command]
fn save_data(data: Value) {
    let mut d = as_object(read_data());
    for (k, v) in as_object(data) {
        if k != "window" {
            d.insert(k, v);
        }
    }
    write_data(&Value::Object(d));
}

#[tauri::command]
fn get_state(app: AppHandle) -> UiState {
    ui_state(&app)
}

#[tauri::command]
fn begin_edit(app: AppHandle) {
    app.state::<AppState>().0.lock().unwrap().editing = true;
    if let Some(win) = main_window(&app) {
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn edit_done(app: AppHandle) {
    let pinned = {
        let st = app.state::<AppState>();
        let mut s = st.0.lock().unwrap();
        s.editing = false;
        s.pinned
    };
    if let (false, Some(h)) = (pinned, main_window(&app).as_ref().and_then(hwnd_of)) {
        win32::send_to_back(h);
    }
}

#[tauri::command]
fn list_processes() -> Vec<win32::Proc> {
    win32::list_processes()
}

#[tauri::command]
async fn pick_game(app: AppHandle) -> Option<system::Picked> {
    let win = main_window(&app);
    let file = tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new().set_title("Choose the game's .exe").add_filter("Programs", &["exe"]);
        if let Some(w) = &win {
            dialog = dialog.set_parent(w);
        }
        dialog.pick_file()
    })
    .await
    .ok()
    .flatten()?;
    tauri::async_runtime::spawn_blocking(move || system::describe_exe(&file)).await.ok()
}

#[tauri::command]
fn notify(title: String, body: String, icon: String) -> bool {
    system::show_toast(&title, &body, &icon)
}

/// Opens a game's saved .exe. Only takes the game's id, so the page can't run any other path.
#[tauri::command]
fn launch_game(id: String) -> Result<(), String> {
    let data = read_data();
    let exe = data["games"]
        .as_array()
        .and_then(|games| games.iter().find(|g| g["id"].as_str() == Some(id.as_str())))
        .and_then(|g| g["exe"].as_str())
        .filter(|s| !s.is_empty())
        .ok_or("No app set for this game")?
        .to_string();
    system::launch(std::path::Path::new(&exe))
}

/* ---------- startup ---------- */

fn main() {
    if !win32::claim_single_instance() {
        return; // already running
    }
    system::migrate_from_gacha_daily();
    system::repair_startup();
    system::register_app_id(APP_ICON_PNG);

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            load_data, save_data, get_state, begin_edit, edit_done, list_processes, pick_game, notify, launch_game
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let saved = read_data().get("window").cloned().unwrap_or(Value::Null);
            let num = |k: &str| saved.get(k).and_then(Value::as_f64);
            let flag = |k: &str| saved.get(k).and_then(Value::as_bool);

            // defaults: 75% background, stuck to the desktop, reminders off, start with Windows on
            app.manage(AppState(Mutex::new(Settings {
                pinned: flag("pinned").unwrap_or(false),
                locked: flag("locked").unwrap_or(false),
                opacity: num("opacity").map(|v| v as u32).unwrap_or(75),
                theme: saved.get("theme").and_then(Value::as_str).unwrap_or("system").to_string(),
                remind: num("remindBefore").map(|v| v as u32).unwrap_or(0),
                editing: false,
            })));
            if flag("startupSet") != Some(true) {
                system::set_startup(true);
            }

            let (w, h) = (num("width").unwrap_or(260.0), num("height").unwrap_or(380.0));
            let (x, y) = match (num("x"), num("y")) {
                (Some(x), Some(y)) => (x, y),
                _ => {
                    let m = app.primary_monitor().ok().flatten();
                    let sw = m.map(|m| m.size().width as f64 / m.scale_factor()).unwrap_or(1920.0);
                    (sw - w - 20.0, 40.0)
                }
            };
            let locked = flag("locked").unwrap_or(false);
            let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()));
            // opt-in debugging port for automated tests; off unless this variable is set
            if let Ok(port) = std::env::var("DAILY_DOOZY_DEVTOOLS_PORT") {
                builder = builder.additional_browser_args(&format!(
                    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"
                ));
            }
            let win = builder
                .title("Daily Doozy")
                .inner_size(w, h)
                .min_inner_size(220.0, 120.0)
                .position(x, y)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .skip_taskbar(true)
                .resizable(!locked)
                .maximizable(false)
                .minimizable(false)
                .visible(false)
                .build()?;

            let app_for_events = handle.clone();
            win.on_window_event(move |e| {
                let app = &app_for_events;
                match e {
                    WindowEvent::Moved(_) | WindowEvent::Resized(_) => save_window_state(app),
                    WindowEvent::Focused(true) => {
                        // in desktop mode, never come in front of other windows (except while editing)
                        let s = app.state::<AppState>();
                        let (pinned, editing) = { let s = s.0.lock().unwrap(); (s.pinned, s.editing) };
                        if !pinned && !editing {
                            if let Some(h) = main_window(app).as_ref().and_then(hwnd_of) {
                                win32::send_to_back(h);
                            }
                        }
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        if let Some(w) = main_window(app) { let _ = w.hide(); }
                    }
                    WindowEvent::ThemeChanged(_) => send_state(app),
                    _ => {}
                }
            });

            TrayIconBuilder::with_id("main")
                .icon(Image::from_bytes(TRAY_PNG)?)
                .tooltip("Daily Doozy")
                .menu(&build_menu(&handle)?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        toggle_widget(tray.app_handle());
                    }
                })
                .build(app)?;

            let _ = win.show();
            apply_mode(&handle);
            save_window_state(&handle);

            // background: report running programs every 15 s, keep the widget un-minimized
            let bg = handle.clone();
            let raw_hwnd = hwnd_of(&win).map(|h| h.0 as isize).unwrap_or(0);
            std::thread::spawn(move || {
                let mut tick: u64 = 0;
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    tick += 1;
                    if tick % 15 == 0 {
                        let _ = bg.emit("procs", win32::list_processes());
                    }
                    let pinned = bg.state::<AppState>().0.lock().unwrap().pinned;
                    if !pinned && raw_hwnd != 0 {
                        win32::restore_if_minimized(HWND(raw_hwnd as _));
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to start Daily Doozy");
}
