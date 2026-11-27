//! Windows integration: toast notifications, "start with Windows", and reading a
//! game's name and icon from its .exe.

use base64::Engine;
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{HSTRING, PCWSTR};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::UI::Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::enums::REG_BINARY;
use winreg::{RegKey, RegValue};

pub const APP_ID: &str = "DailyDoozy.Widget";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Daily Doozy";
/// Names from before the rename, cleaned up on start.
const OLD_RUN_VALUE: &str = "Gacha Daily";
const OLD_APP_ID: &str = "GachaDaily.Widget";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

/// %APPDATA%\daily-doozy
pub fn data_dir() -> PathBuf {
    appdata().join("daily-doozy")
}

/// The app used to be called Gacha Daily. On first start under the new name, bring the
/// old games and settings over, and drop the old startup entry and notification name
/// (the old startup entry would point at an exe that no longer exists).
pub fn migrate_from_gacha_daily() {
    let old = appdata().join("gacha-daily-widget").join("data.json");
    let new = data_dir().join("data.json");
    if !new.exists() && old.exists() {
        let _ = std::fs::create_dir_all(data_dir());
        let _ = std::fs::copy(&old, &new);
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(run) = hkcu.open_subkey_with_flags(RUN_KEY, winreg::enums::KEY_SET_VALUE) {
        // start with Windows was on under the old name → keep it on under the new one
        if run.delete_value(OLD_RUN_VALUE).is_ok() {
            set_startup(true);
        }
    }
    let _ = hkcu.delete_subkey_all(format!(r"Software\Classes\AppUserModelId\{OLD_APP_ID}"));
}

/* ---------- notifications ---------- */

/// Registers the app id so Windows shows our toasts with the app's name and icon.
pub fn register_app_id(icon_png: &[u8]) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let icon = dir.join("app-icon.png");
    let _ = std::fs::write(&icon, icon_png);
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(PCWSTR(HSTRING::from(APP_ID).as_ptr()));
    }
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey(format!(r"Software\Classes\AppUserModelId\{APP_ID}")) {
        let _ = key.set_value("DisplayName", &"Daily Doozy");
        let _ = key.set_value("IconUri", &icon.to_string_lossy().to_string());
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Saves a `data:image/png;base64,...` icon to a temp file for the toast to show.
fn icon_file(data_url: &str) -> Option<PathBuf> {
    let b64 = data_url.split_once("base64,")?.1;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let dir = std::env::temp_dir().join("daily-doozy");
    std::fs::create_dir_all(&dir).ok()?;
    let mut hash: u64 = 1469598103934665603; // FNV-1a, just to name the file
    for b in &bytes {
        hash = (hash ^ *b as u64).wrapping_mul(1099511628211);
    }
    let path = dir.join(format!("icon-{hash:016x}.png"));
    if !path.exists() {
        std::fs::write(&path, &bytes).ok()?;
    }
    Some(path)
}

pub fn show_toast(title: &str, body: &str, icon_data_url: &str) -> bool {
    let image = icon_file(icon_data_url)
        .map(|p| format!(r#"<image placement="appLogoOverride" src="{}"/>"#, xml_escape(&p.to_string_lossy())))
        .unwrap_or_default();
    let xml = format!(
        r#"<toast><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text>{}</binding></visual></toast>"#,
        xml_escape(title),
        xml_escape(body),
        image
    );
    let run = || -> windows::core::Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
    };
    run().is_ok()
}

/* ---------- start with Windows ---------- */

fn exe_command() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    format!("\"{}\"", exe.display())
}

/// Windows 11 also keeps an on/off switch per startup entry (Settings > Apps > Startup).
/// On newer builds an entry with no switch saved is skipped at sign-in, so we write
/// "on" ourselves. First byte: even = on, odd = turned off by the user.
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

fn approved_state() -> Option<bool> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(APPROVED_KEY).ok()?;
    let v = key.get_raw_value(RUN_VALUE).ok()?;
    v.bytes.first().map(|b| b % 2 == 0)
}

fn set_approved(on: bool) {
    if let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(APPROVED_KEY) {
        if on {
            let bytes = vec![2u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            let _ = key.set_raw_value(RUN_VALUE, &RegValue { bytes, vtype: REG_BINARY });
        } else {
            let _ = key.delete_value(RUN_VALUE);
        }
    }
}

fn run_entry_is_ours() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>(RUN_VALUE))
        .map(|v| v == exe_command())
        .unwrap_or(false)
}

/// On only if Windows will actually run it: our entry exists and isn't switched off.
pub fn startup_enabled() -> bool {
    run_entry_is_ours() && approved_state() == Some(true)
}

pub fn set_startup(on: bool) {
    if let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY) {
        if on {
            let _ = key.set_value(RUN_VALUE, &exe_command());
        } else {
            let _ = key.delete_value(RUN_VALUE);
        }
    }
    set_approved(on);
}

/// Fixes entries written by 1.0.0, which set the startup entry but not the switch, so
/// Windows skipped them. Leaves it alone if you turned it off in Settings.
pub fn repair_startup() {
    if run_entry_is_ours() && approved_state().is_none() {
        set_approved(true);
    }
}

/* ---------- launching a game ---------- */

/// Opens the exe the way double-clicking it would: in its own folder, and with the
/// admin prompt if the game needs one (CreateProcess can't do that part).
pub fn launch(exe: &Path) -> Result<(), String> {
    if !exe.is_file() {
        return Err(format!("Can't find {}", exe.display()));
    }
    let dir = exe.parent().map(|d| HSTRING::from(d.as_os_str())).unwrap_or_default();
    let file = HSTRING::from(exe.as_os_str());
    let result = unsafe {
        ShellExecuteW(None, &HSTRING::from("open"), &file, PCWSTR::null(), &dir, SW_SHOWNORMAL)
    };
    if result.0 as isize > 32 {
        Ok(())
    } else {
        Err("Windows couldn't open the game".into())
    }
}

/* ---------- "Add game": name and icon from the picked .exe ---------- */

#[derive(Serialize)]
pub struct Picked {
    pub exe: String,
    pub name: String,
    pub icon: String,
}

const GENERIC: [&str; 10] = ["client", "game", "launcher", "unrealgame", "unity", "shipping", "win64", "binaries", "bin", "x64"];
fn is_generic(s: &str) -> bool {
    GENERIC.contains(&s.to_ascii_lowercase().as_str())
}

/// Product name if it says something; otherwise the nearest meaningful folder name.
fn guess_name(file: &Path, product: &str) -> String {
    let product = product.trim();
    if !product.is_empty() && !is_generic(product) && product.chars().count() <= 40 {
        return product.to_string();
    }
    let folder = file
        .ancestors()
        .skip(1)
        .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
        .find(|n| !is_generic(n));
    folder
        .map(str::to_string)
        .unwrap_or_else(|| file.file_stem().and_then(|s| s.to_str()).unwrap_or("Game").to_string())
}

/// Reads the exe's version info and icon with PowerShell. The path is passed in an
/// environment variable so PowerShell only ever reads it as text; the program is never run.
pub fn describe_exe(file: &Path) -> Picked {
    const SCRIPT: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Drawing
$p = $env:GD_EXE
$v = (Get-Item -LiteralPath $p).VersionInfo
$n = if ($v.ProductName) { $v.ProductName } else { $v.FileDescription }
$i = ''
try {
  $b = [System.Drawing.Icon]::ExtractAssociatedIcon($p).ToBitmap()
  $ms = New-Object IO.MemoryStream
  $b.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
  $i = [Convert]::ToBase64String($ms.ToArray())
} catch {}
@{ name = "$n"; icon = $i } | ConvertTo-Json -Compress
"#;
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("GD_EXE", file)
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let parsed: serde_json::Value = out
        .ok()
        .and_then(|o| serde_json::from_slice(&o.stdout).ok())
        .unwrap_or(serde_json::Value::Null);
    let product = parsed["name"].as_str().unwrap_or("").lines().next().unwrap_or("");
    let icon = parsed["icon"].as_str().unwrap_or("");
    Picked {
        exe: file.to_string_lossy().to_string(),
        name: guess_name(file, product),
        icon: if icon.is_empty() { String::new() } else { format!("data:image/png;base64,{icon}") },
    }
}
