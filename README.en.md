# 🎱 PinballForge

<p align="center">
  🇩🇪 <a href="README.md">Deutsch</a> &nbsp;|&nbsp; 🇬🇧 <strong>English</strong>
</p>

> **The classic *3D Pinball for Windows – Space Cadet*, reimplemented in modern Rust.**  
> *Same table, same physics, same music – native and in the browser.*

<p align="center">
  <a href="https://skuldasbig.github.io/pinballforge/">
    <strong>🎮 Play directly in the browser (WebAssembly)</strong>
  </a>
</p>

<p align="center">
  <img src="docs/menu.png" alt="PinballForge: loading the original files in the browser" width="49%">
  <img src="docs/game.png" alt="PinballForge: gameplay on the Space Cadet table" width="49%">
</p>

The user interface is currently in German.

---

## 📖 About the Project

Anyone who had a Windows XP machine knows it: the Space Cadet pinball table. Pull the plunger, launch the ball, accept missions, climb from cadet to admiral – and don't nudge the table too hard.

**PinballForge** brings the game to today's systems: no legacy Windows APIs, one code base for Windows, Linux and the web.

---

## 🔬 How was PinballForge made?

PinballForge is not a recreation "by eye". It was derived step by step from the original:

1. 🔍 **Reverse engineering:** the original `Pinball.exe` was mechanically lifted to C.
2. 🧹 **Cleanup:** that code was turned into readable C, module by module.
3. 🦀 **Port:** the clean C was ported to Rust, with comparison tests for each module.

The yardstick is a set of **19 recorded game runs** ("golden traces"): ball position, velocity, score, random number counter and a checksum of the frame, frame by frame. The Rust version has to reproduce them **byte for byte**.

---

## ⚠️ Important: Original Files & Copyright

This repository contains **no original game files** (no graphics, sounds, music or executables). The screenshots above show the game with the original data loaded.

To play you need the original package:

* 📥 **[3D Pinball for Windows on archive.org](https://archive.org/details/3-d-pinball-for-windows.-7z)** (`3D Pinball for Windows.7z`, about 1 MB)

Mainly `Pinball.exe`, `PINBALL.DAT`, `FONT.DAT`, the `.WAV` files and `PINBALL.MID` are used.

---

## 🚀 Getting Started

### 🌐 In the browser

1. [Open PinballForge](https://skuldasbig.github.io/pinballforge/).
2. Drag the archive (`.7z` or `.zip`) into the window or pick it with the button.
3. Done. The files are unpacked **locally only** in your browser and stored in IndexedDB – next time the game starts right away.

### 🖥️ Windows & Linux

<p align="center">
  <img src="docs/windows.png" alt="PinballForge as a Windows application" width="70%">
</p>

Ready-made packages are under **Releases**: **Windows x86_64** (`.zip`) and **Linux x86_64** (`.AppImage` and `.tar.gz`).

1. Unpack the original package.
2. Put PinballForge into the same folder:
   ```text
   pinball/
   ├── pinballforge.exe      (Linux: pinballforge or the AppImage)
   ├── TimGM6mb.sf2          (shipped with the package, built into the AppImage)
   ├── Pinball.exe
   ├── PINBALL.DAT
   ├── FONT.DAT
   ├── PINBALL.MID
   └── SOUND*.WAV
   ```
3. Run it.

Or keep the folders separate: `pinballforge --assets <path>` or the `PB_ASSETS` environment variable.

---

## 🎮 Controls

| Action | Keyboard | Controller (Xbox layout) |
| :--- | :--- | :--- |
| Left flipper | <kbd>Z</kbd> | <kbd>LB</kbd> / <kbd>LT</kbd> |
| Right flipper | <kbd>/</kbd> | <kbd>RB</kbd> / <kbd>RT</kbd> |
| Plunger | hold and release <kbd>Space</kbd> | <kbd>A</kbd> / right stick down |
| Nudge from the left | <kbd>X</kbd> | <kbd>X</kbd> / left stick left |
| Nudge from the right | <kbd>.</kbd> | <kbd>B</kbd> / left stick right |
| Nudge from below | <kbd>↑</kbd> | <kbd>Y</kbd> / left stick up |
| New game | <kbd>F2</kbd> | <kbd>Back</kbd> |
| Pause | <kbd>F3</kbd> | <kbd>Start</kbd> |
| Fullscreen | <kbd>F4</kbd> or <kbd>Alt</kbd>+<kbd>Enter</kbd> | – |

Keys can be remapped under **Optionen** (options).

🔊 **Sound and music** are toggled under **Optionen** as well. As in the original, music is off at first.

---

## 🕹️ Cheats

As in the original: just type during a running game (not in demo mode, not while paused, and only while no mission is selected).

| Type | Effect |
| :--- | :--- |
| `1max` | Extra ball |
| `bmax` | Lost balls keep coming back – until the next plunger launch or a tilt |
| `gmax` | Opens the gravity well |
| `rmax` | Next rank |
| `hidden test` | Test mode: afterwards every <kbd>R</kbd> promotes you one rank |
| <kbd>B</kbd> | Test mode: one more ball (20 at most) |
| <kbd>H</kbd> | Test mode: high score entry with 1,000,000,000 points |
| <kbd>M</kbd> | Test mode: shows the amount of loaded game data (the original shows its memory use here) |

> Cheating keeps you off the high score list. Letters that are bound to a game key still do their job – the final <kbd>X</kbd> nudges the table, as in the original.

---

## ✨ Features

- 🎯 **Faithful:** physics, rules and rendering are checked against recorded game runs.
- 👥 **1 to 4 players**, taking turns.
- 🏆 **Persistent high scores** (desktop: file, web: browser storage).
- 🎵 **Theme music** from `PINBALL.MID` with a software synthesizer – sounds the same everywhere.
- 🎮 **Controller support** with hot-plugging.
- 🤖 **Demo mode** (`--demo`, or `?demo=1` in the web address).
- 🦀 **One code base** with `egui`/OpenGL for Windows, Linux and WebAssembly.

---

## 🛠️ Building from Source

### Requirements

* [Rust](https://www.rust-lang.org/) – `rustup` picks the right version from [rust-toolchain.toml](rust-toolchain.toml)
* Linux only:
  ```bash
  sudo apt-get install pkg-config libasound2-dev libudev-dev libx11-dev libxcursor-dev \
    libxrandr-dev libxi-dev libxinerama-dev libgl1-mesa-dev libwayland-dev libxkbcommon-dev
  ```

### Build & Run

```bash
# Desktop (Windows / Linux)
cargo run --release -p pinball-app -- --assets <folder-with-original-files>

# Web
cargo install trunk --version 0.22.2 --locked
cd crates/pinball-app
trunk serve --release
```

`trunk build --release` writes the web build to `dist/`. It needs a web server (opening `index.html` directly does not work).

### Tests

```bash
cargo test --workspace
```

Without the original files, tests that need them are skipped (including the golden traces). Full run:

```bash
PB_ASSETS=<unpacked-folder> PB_ARCHIVE=<path-to-7z> cargo test --workspace --release
```

---

## 🗂️ Project Layout

| Folder | Content |
| :--- | :--- |
| `crates/pinball-engine` | Game logic: physics, components, rules, rendering, sound mixer |
| `crates/pinball-assets` | Reading and validating the original files (`.DAT`, `.WAV`, resources, `.7z`/`.zip`) |
| `crates/pinball-platform` | Interfaces for time, storage, audio and files |
| `crates/pinball-platform-native` | Windows and Linux implementation |
| `crates/pinball-platform-web` | Browser implementation |
| `crates/pinball-app` | User interface, input, music |
| `crates/pinball-sim` | Headless simulator and golden trace tests |
| `soundfont` | SoundFont for the music |
| `tests` | Reference values (numbers only, no original data) |
| `docs` | Screenshots |

---

## 🚢 Pipeline

[GitHub Actions](.github/workflows/build.yml) tests and builds for Windows, Linux and web on every push and pull request.

* Push to `main` → the web version is published to **GitHub Pages** (select "GitHub Actions" once under *Settings → Pages*).
* Tag `v*` (e.g. `v0.1.0`) → **GitHub release** with all packages.

---

## ⚖️ License & Legal Notice

PinballForge is a fan and preservation project, not affiliated with Microsoft, Maxis or Cinematronics. All trademarks and original data belong to their respective owners.

The SoundFont `TimGM6mb.sf2` by Tim Brechbill is licensed under the GNU GPL 2 – see [soundfont/LIZENZ.txt](soundfont/LIZENZ.txt).
