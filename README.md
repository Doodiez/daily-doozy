<div align="center">

<img src="icons/256x256.png" width="88" alt="Daily Doozy icon" />

# Daily Doozy

**A tiny glass widget for your Windows desktop that keeps track of your gacha dailies.**<br>
Open the game, and today's box ticks itself.

![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square&logo=windows&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-Tauri%202-CE422B?style=flat-square&logo=rust&logoColor=white)
![Size](https://img.shields.io/badge/size-~3.5%20MB-8b6dff?style=flat-square)
![Offline](https://img.shields.io/badge/no%20account-100%25%20offline-3ee6b0?style=flat-square)

<a href="https://github.com/Doodiez/daily-doozy/releases/latest"><img src="https://img.shields.io/github/v/release/Doodiez/daily-doozy?style=for-the-badge&label=Download&color=8b6dff&logo=windows&logoColor=white" alt="Download the latest release" /></a>

<br>

<img src="docs/hero.png" alt="Daily Doozy in dark and light themes" width="100%" />

</div>

<br>

## ✨ What it does

|  |  |
|---|---|
| 🎯 **Ticks itself** | Pick each game's `.exe` once. When the game is running, that day counts as done. No buttons to remember. |
| ▶️ **One click to play** | Click a game's icon, confirm, and it launches. |
| ⏰ **Per-game reset times** | Each game resets at its own hour, in your computer's time, with a live countdown. |
| 🔥 **Streaks** | See how many days in a row you've kept each game going. |
| 🔔 **Reminders** | Optional Windows notification a set time before reset, only for games you haven't played yet. |
| 🖐️ **Drag to reorder** | Hold a row and drag it where you want it. |
| 🪟 **Lives on your desktop** | Sits behind your windows like a Rainmeter skin and survives <kbd>Win</kbd> + <kbd>D</kbd>. You can also pin it on top. |
| 🎨 **Glass look** | Dark, light, or follow Windows. Six background strengths from fully transparent to 90%. |
| 🪶 **Tiny** | One ~3.5 MB `.exe` that uses about 30 MB of memory. It runs on the WebView2 that's already built into Windows. |

<br>

<table>
<tr>
<td width="50%" valign="top">

### ▶️ Click the icon to play

The widget asks first, so a stray click never starts a game. Cancel, <kbd>Esc</kbd>, or just wait a few seconds and the question goes away.

<img src="docs/play.png" alt="Play confirmation in the widget" width="100%" />

</td>
<td width="50%" valign="top">

### 🛠️ Add a game in seconds

Choose **+ Add game** and pick the game's `.exe`. Its name and icon are filled in for you. Then set when its daily resets.

<img src="docs/editor.png" alt="Game editor" width="100%" />

</td>
</tr>
</table>

<br>

## 🚀 Get started

1. **Download** `DailyDoozy-x.y.z-x64.exe` from the [latest release](https://github.com/Doodiez/daily-doozy/releases/latest), or [build it yourself](#-build-from-source).
2. Put it somewhere permanent, for example `%LOCALAPPDATA%\Programs\Daily Doozy\`, and run it. Nothing to install.
3. Right-click the tray icon → **Edit games…** → **+ Add game**, and pick your game's `.exe`.

That's it. **Start with Windows** turns itself on the first time, and you can turn it off in the tray menu.

> [!TIP]
> Pick the game's own `.exe` rather than its launcher. Then the day only ticks when you're actually in the game.

> [!NOTE]
> The `.exe` isn't code-signed, so Windows SmartScreen may say *"Windows protected your PC"* the first time. Click **More info** → **Run anyway**. You can check the file against the SHA-256 shown on the release page.

<br>

## 🧭 Tray menu

Everything is in the tray icon, so the widget itself stays clean.

| Item | What it does |
|---|---|
| **Show / Hide** | Hides or shows the widget. Left-clicking the tray icon does the same. |
| **Edit games…** | Add, rename, recolor or remove games, and set reset times. |
| **Background** | Transparent · 15% · 30% · 50% · 75% · 90% |
| **Theme** | Match Windows · Dark · Light |
| **Remind me** | Off, or 15 min to 6 hours before reset. Also has **Send a test reminder**. |
| **Stick to desktop / Always on top** | Keep it behind your windows, or above them. |
| **Lock position** | Stops the widget from being moved or resized. |
| **Start with Windows** | Launches it when you sign in. |

<br>

## 🔍 How it knows you played

Every 15 seconds, Daily Doozy looks at which programs are running and compares them with the `.exe` you picked:

- **The same file** counts.
- **Another program in the same game folder** counts too. That covers games that start a differently named process.
- **Games that run as administrator** hide their file path, so for those it matches by the `.exe` name.

Once a game has been seen running, today stays ticked, even after you close it. While a game is running it can't be unticked. A **game day** runs from one reset to the next, so playing at 2 AM before a 4 AM reset still counts for the day before.

<br>

## 🔒 Privacy

Daily Doozy is fully offline. It needs no account, sends no data and has no telemetry. Everything is saved in one file on your PC:

```
%APPDATA%\daily-doozy\data.json
```

<br>

## 🔧 Build from source

You need [Rust](https://rustup.rs) and the MSVC build tools (Visual Studio Build Tools with the *Desktop development with C++* workload).

```powershell
git clone https://github.com/Doodiez/daily-doozy.git
cd daily-doozy
cargo build --release
```

Your app is at `target\release\daily-doozy.exe`.

<details>
<summary><b>Build fails with <code>LNK1104</code>?</b></summary>
<br>

The MSVC linker can't handle very long folder paths. Point Cargo's output at a short folder by creating `.cargo\config.toml` in the project:

```toml
[build]
target-dir = "C:/build/daily-doozy"
```

</details>

<details>
<summary><b>Project layout</b></summary>
<br>

| Path | What's there |
|---|---|
| `src/main.rs` | App setup, tray menu, the widget window, commands the page can call |
| `src/win32.rs` | Sticking to the desktop, listing running programs, single instance |
| `src/system.rs` | Notifications, start with Windows, reading a game's name and icon, launching games |
| `ui/` | The widget itself: `index.html`, `style.css`, `renderer.js`, and `api.js` (the bridge to Rust) |
| `icons/` | App and tray icons |
| `docs/` | Images for this page |

</details>

<br>

<div align="center">
<sub>Made for people with too many dailies. ✦ Built with <a href="https://tauri.app">Tauri</a> and Rust.</sub>
</div>
