# Daily Doozy

A small desktop widget for Windows that tracks which gacha games you've done your dailies in today.

- **Sits on the desktop** like a Rainmeter skin: it stays behind your windows and survives Show desktop (Win+D).
- **Ticks itself.** Pick each game's .exe. When the game is running, that day counts as done.
- **One click to play.** Click a game's icon, confirm, and the game opens.
- **Per-game daily reset** in your computer's time, with a countdown and a streak counter.
- **Reminders** (optional) a chosen time before reset for games you haven't played yet.
- **Drag to reorder** games.
- **Glass look** with dark and light themes. All settings live in the tray icon menu.
- **Tiny:** one ~3.5 MB .exe, built with Rust and [Tauri](https://tauri.app). It uses the WebView2 that comes with Windows.

## Use it

1. Download or build `daily-doozy.exe` and put it anywhere, for example `%LOCALAPPDATA%\Programs\Daily Doozy\`.
2. Run it. It turns on "Start with Windows" the first time; you can switch that off in the tray menu.
3. Right-click the tray icon → **Edit games** → **+ Add game**, then pick the game's .exe.

Your games and settings are saved in `%APPDATA%\daily-doozy\data.json`.

## Build

You need [Rust](https://rustup.rs) and the MSVC build tools.

```powershell
cargo build --release
```

The app is at `target\release\daily-doozy.exe`.

If the project folder's path is very long, the MSVC linker can fail with `LNK1104`. In that case, point Cargo's output at a short folder by creating `.cargo\config.toml`:

```toml
[build]
target-dir = "C:/build/daily-doozy"
```

## Layout

| Path | What's there |
|---|---|
| `src/main.rs` | App setup, tray menu, window, commands for the page |
| `src/win32.rs` | Desktop pinning, process list, single instance |
| `src/system.rs` | Notifications, start with Windows, reading a game's name and icon, launching games |
| `ui/` | The widget itself: `index.html`, `style.css`, `renderer.js`, and `api.js` (the bridge to Rust) |
| `icons/` | App and tray icons |
