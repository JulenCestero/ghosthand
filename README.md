<div align="center">

<img src="assets/icon.png" width="112" alt="Ghosthand icon">

# Ghosthand

Simulates human mouse and keyboard activity on your computer.

[![CI](https://github.com/JulenCestero/ghosthand/actions/workflows/ci.yml/badge.svg)](https://github.com/JulenCestero/ghosthand/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/JulenCestero/ghosthand?color=6366F1)](https://github.com/JulenCestero/ghosthand/releases)
[![Windows](https://img.shields.io/badge/Windows-supported-0078D4?logo=windows&logoColor=white)](#install)
[![macOS](https://img.shields.io/badge/macOS-experimental-555555?logo=apple&logoColor=white)](#install)
[![Linux](https://img.shields.io/badge/Linux_X11-experimental-E95420?logo=linux&logoColor=white)](#install)
[![Rust](https://img.shields.io/badge/rust-2024_edition-DEA584?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![License: MIT](https://img.shields.io/badge/license-MIT-14B8A6)](LICENSE)

<img src="assets/readme/screenshots.png" width="760" alt="Ghosthand in dark and light themes">

</div>

Ghosthand is a small desktop app that simulates a person at the computer. It moves the mouse along natural curves, clicks, and types text with a human rhythm. You draw the area where it can act, set the timing, and press Start.

## Features

<table>
<tr>
<td width="50%" valign="top">
<img src="assets/readme/pentagon.svg" width="20" align="left">&nbsp;<b>Area by clicks</b><br>
Draw a rectangle with two clicks, or a polygon of any shape (concave too) on a capture of your screen. The cursor never leaves it.
</td>
<td width="50%" valign="top">
<img src="assets/readme/mouse-pointer-click.svg" width="20" align="left">&nbsp;<b>Clicks only when still</b><br>
The mouse follows curved paths that speed up and slow down. A click comes only after the movement ends and the cursor settles on its target.
</td>
</tr>
<tr>
<td valign="top">
<img src="assets/readme/keyboard.svg" width="20" align="left">&nbsp;<b>Human typing</b><br>
Random keys, or your own text typed one line at a time at a set speed, with varied pauses and typos that get corrected. It starts over after the last line.
</td>
<td valign="top">
<img src="assets/readme/command.svg" width="20" align="left">&nbsp;<b>Global hotkey</b><br>
Start and stop from anywhere with F6, or any key combination you choose. It works when the window is minimized.
</td>
</tr>
<tr>
<td valign="top">
<img src="assets/readme/timer.svg" width="20" align="left">&nbsp;<b>Run limit</b><br>
Run without a limit, for a set time, or until a clock time. The status ring counts down to the end.
</td>
<td valign="top">
<img src="assets/readme/sun-moon.svg" width="20" align="left">&nbsp;<b>Dark and light themes</b><br>
Dark by default. Your choice is saved with the rest of the settings.
</td>
</tr>
<tr>
<td valign="top">
<img src="assets/readme/languages.svg" width="20" align="left">&nbsp;<b>English and Spanish</b><br>
The app starts in the language of your system and you can switch it in the header.
</td>
<td valign="top">
<img src="assets/icon.png" width="20" align="left">&nbsp;<b>Small and native</b><br>
One executable written in Rust with egui, for Windows, macOS and Linux. No runtime, no installer, no network access.
</td>
</tr>
</table>

## How a click happens

```mermaid
flowchart TD
    A[Pick a random point in the area] --> B[Move along a curved path]
    B --> C[Settle for 0.15 to 0.45 s]
    C --> D{Cursor still on target?}
    D -->|yes| E[Click]
    D -->|no| F[Skip the click]
    E --> G[Wait the interval ± delta]
    F --> G
    G --> A
```

Only one simulation thread can use the mouse and keyboard at a time, so a click and a movement never overlap, even after a fast Stop and Start.

## Install

| Platform | Status | Download |
| --- | --- | --- |
| Windows 10 and 11 | Supported | [ghosthand-windows-x86_64.exe](https://github.com/JulenCestero/ghosthand/releases/latest/download/ghosthand-windows-x86_64.exe) |
| macOS 13 or later (Apple silicon) | Experimental | [ghosthand-macos-arm64.tar.gz](https://github.com/JulenCestero/ghosthand/releases/latest/download/ghosthand-macos-arm64.tar.gz) |
| Linux with an X11 session | Experimental | [ghosthand-linux-x86_64.tar.gz](https://github.com/JulenCestero/ghosthand/releases/latest/download/ghosthand-linux-x86_64.tar.gz) |

Experimental means that the macOS and Linux builds compile and pass the tests in CI, but nobody has tried them on real hardware yet. Reports in the issues are welcome.

### Windows

Download the executable and run it. If Windows SmartScreen shows a warning, select More info, then Run anyway. The executable is not code-signed.

### macOS

1. Extract the archive and remove the download quarantine:

   ```bash
   tar -xzf ghosthand-macos-arm64.tar.gz
   xattr -d com.apple.quarantine ghosthand
   ./ghosthand
   ```

2. In System Settings, open Privacy & Security. Give Accessibility (to move the mouse and type) and Screen Recording (to draw the area) to the app that starts Ghosthand, for example Terminal.

### Linux

Ghosthand needs an X11 session. Wayland does not let apps move the mouse or place windows, so it does not work there yet.

```bash
tar -xzf ghosthand-linux-x86_64.tar.gz
./ghosthand
```

### Build with Cargo

If you have [Rust](https://rustup.rs) 1.95 or later, run:

```bash
cargo install --git https://github.com/JulenCestero/ghosthand --locked
```

On Linux, install the system libraries first (Debian and Ubuntu names):

```bash
sudo apt-get install -y libxcb1-dev libxkbcommon-dev libxdo-dev libpipewire-0.3-dev libclang-dev libgbm-dev libegl1-mesa-dev libwayland-dev
```

## Quick start

1. Open Ghosthand and click the Area row.
2. Select Rectangle (2 clicks) and click two opposite corners on the screen. For any other shape, select New polygon, click each vertex and press Enter.
3. Set the click interval and its delta. Each wait is a random value between interval minus delta and interval plus delta.
4. Optional: in Keyboard, select Random keys or Text, and paste the text to type.
5. Optional: in Duration, set a run time or an end time.
6. Press Start or F6. Press Stop or F6 again to stop.

On the area screen, right click or Backspace removes the last point, and Esc cancels.

> [!WARNING]
> Ghosthand moves your real mouse and types into the window that has focus. Before you press Start, open the window that must receive the input.

## Configuration

Ghosthand saves its settings in `app.ron` when you close it. All settings are in the window. There are no command-line options.

| Platform | Settings folder |
| --- | --- |
| Windows | `%APPDATA%\ghosthand\data` |
| macOS | `~/Library/Application Support/ghosthand` |
| Linux | `~/.local/share/ghosthand` |

| Setting | Default | Notes |
| --- | --- | --- |
| Click interval | 3.0 s ± 2.0 s | Minimum wait is 0.2 s |
| Keyboard | Off | Random keys or text |
| Typing speed | 45 wpm | Pauses vary per character |
| Duration | No limit | A set time, or until a clock time |
| Hotkey | F6 | Ctrl, Alt and Shift combinations work |
| Theme | Dark | Dark or light |
| Language | System language | English or Spanish |

The area must be on the primary monitor.

## Build from source

```bash
git clone https://github.com/JulenCestero/ghosthand
cd ghosthand
cargo run --release
```

Run the checks that CI runs:

```powershell
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

### Regenerate the icon

`tools/make_icon.py` draws `assets/icon.png` and `assets/icon.ico`. Run it with [uv](https://docs.astral.sh/uv/):

```powershell
uv run tools/make_icon.py assets
```

### Test hooks

Two environment variables help to test the app without touching your settings or your screen.

| Variable | Effect |
| --- | --- |
| `GHOSTHAND_CONFIG_FILE` | Path of another settings file (`.ron`) to use instead of the default one. |
| `GHOSTHAND_SNAPSHOT` | `path.bmp[;open=area\|clicks\|keyboard\|duration\|hotkey][;start]`. The app renders itself to a BMP file and exits. It does not need the screen, so it works while the session is locked. `start` works only in debug builds. |

## Contributing

Bug reports, ideas and pull requests are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before you start.

## License

Ghosthand is released under the [MIT License](LICENSE).

The app embeds the [Inter](https://rsms.me/inter/) font under the SIL Open Font License 1.1 (`assets/fonts/OFL.txt`). The README icons come from [Lucide](https://lucide.dev) under the ISC License.
