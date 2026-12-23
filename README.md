# 🎱 PinballForge

<p align="center">
  🇩🇪 <strong>Deutsch</strong> &nbsp;|&nbsp; 🇬🇧 <a href="README.en.md">English</a>
</p>

> **Der Klassiker *3D Pinball for Windows – Space Cadet* als Reimplementierung in modernem Rust.**  
> *Derselbe Tisch, dieselbe Physik, dieselbe Musik – nativ und im Browser.*

<p align="center">
  <a href="https://skuldasbig.github.io/pinballforge/">
    <strong>🎮 Direkt im Browser spielen (WebAssembly)</strong>
  </a>
</p>

<p align="center">
  <img src="docs/menu.png" alt="PinballForge: Originaldateien im Browser laden" width="49%">
  <img src="docs/game.png" alt="PinballForge: Spielszene auf dem Space-Cadet-Tisch" width="49%">
</p>

---

## 📖 Über das Projekt

Jeder, der einen Rechner mit Windows XP hatte, kennt ihn: den Space-Cadet-Flipper. Federzug spannen, Kugel abschießen, Missionen annehmen, vom Kadetten zum Admiral aufsteigen – und bloß nicht zu fest am Tisch rütteln.

**PinballForge** bringt dieses Spiel auf heutige Systeme: ohne alte Windows-Schnittstellen, mit einer Codebasis für Windows, Linux und das Web.

---

## 🔬 Wie ist PinballForge entstanden?

PinballForge ist kein Nachbau „nach Augenmaß“, sondern entstand schrittweise aus der Analyse des Originals:

1. 🔍 **Reverse Engineering:** Die originale `Pinball.exe` wurde maschinell in C-Code übertragen.
2. 🧹 **Bereinigung:** Dieser Code wurde Modul für Modul in lesbares C überführt.
3. 🦀 **Portierung:** Das saubere C wurde nach Rust übertragen, jedes Modul mit Vergleichstests.

Die Messlatte sind **19 aufgezeichnete Spielverläufe** („Golden-Traces“): Ballposition, Geschwindigkeit, Punktestand, Zufallszähler und Prüfsumme des Bildes, Frame für Frame. Die Rust-Version muss sie **byteidentisch** reproduzieren.

---

## ⚠️ Wichtig: Originaldateien & Copyright

Dieses Repository enthält **keine Original-Dateien** des Spiels (keine Grafiken, Sounds, Musik oder Programmdateien). Die Bildschirmfotos oben zeigen das Spiel mit geladenen Originaldaten.

Zum Spielen brauchst du das Originalpaket:

* 📥 **[3D Pinball for Windows auf archive.org](https://archive.org/details/3-d-pinball-for-windows.-7z)** (`3D Pinball for Windows.7z`, ca. 1 MB)

Benötigt werden daraus vor allem `Pinball.exe`, `PINBALL.DAT`, `FONT.DAT`, die `.WAV`-Dateien und `PINBALL.MID`.

---

## 🚀 Spiel starten

### 🌐 Im Browser

1. [PinballForge öffnen](https://skuldasbig.github.io/pinballforge/).
2. Das Archiv (`.7z` oder `.zip`) ins Fenster ziehen oder über den Button auswählen.
3. Fertig. Die Dateien werden **nur lokal** in deinem Browser entpackt und in IndexedDB gespeichert – beim nächsten Besuch startet das Spiel sofort.

### 🖥️ Windows & Linux

<p align="center">
  <img src="docs/windows.png" alt="PinballForge als Windows-Programm" width="70%">
</p>

Fertige Pakete gibt es unter **Releases**: **Windows x86_64** (`.zip`) und **Linux x86_64** (`.AppImage` und `.tar.gz`).

1. Das Originalpaket entpacken.
2. PinballForge in denselben Ordner legen:
   ```text
   pinball/
   ├── pinballforge.exe      (Linux: pinballforge oder das AppImage)
   ├── TimGM6mb.sf2          (liegt dem Paket bei, im AppImage schon enthalten)
   ├── Pinball.exe
   ├── PINBALL.DAT
   ├── FONT.DAT
   ├── PINBALL.MID
   └── SOUND*.WAV
   ```
3. Starten.

Alternativ bleiben die Ordner getrennt: `pinballforge --assets <Pfad>` oder die Umgebungsvariable `PB_ASSETS`.

---

## 🎮 Steuerung

| Aktion | Tastatur | Controller (Xbox-Layout) |
| :--- | :--- | :--- |
| Linker Flipper | <kbd>Z</kbd> | <kbd>LB</kbd> / <kbd>LT</kbd> |
| Rechter Flipper | <kbd>/</kbd> | <kbd>RB</kbd> / <kbd>RT</kbd> |
| Federzug (Abschuss) | <kbd>Leertaste</kbd> halten und loslassen | <kbd>A</kbd> / rechter Stick nach unten |
| Tisch von links stoßen | <kbd>X</kbd> | <kbd>X</kbd> / linker Stick links |
| Tisch von rechts stoßen | <kbd>.</kbd> | <kbd>B</kbd> / linker Stick rechts |
| Tisch von unten stoßen | <kbd>↑</kbd> | <kbd>Y</kbd> / linker Stick hoch |
| Neues Spiel | <kbd>F2</kbd> | <kbd>Back</kbd> |
| Pause | <kbd>F3</kbd> | <kbd>Start</kbd> |
| Vollbild | <kbd>F4</kbd> oder <kbd>Alt</kbd>+<kbd>Enter</kbd> | – |

Die Tasten lassen sich unter **Optionen** neu belegen (auf deutschen Tastaturen lohnt sich das für den rechten Flipper).

🔊 **Ton und Musik** schaltest du ebenfalls unter **Optionen**. Die Musik ist – wie im Original – zunächst aus.

---

## 🕹️ Cheats

Wie im Original: während eines laufenden Spiels einfach eintippen (nicht in der Demo, nicht in der Pause, und nur solange keine Mission gewählt ist).

| Eintippen | Wirkung |
| :--- | :--- |
| `1max` | Extraball |
| `bmax` | Verlorene Kugeln kommen immer wieder – bis zum nächsten Abschuss vom Federzug oder einem Tilt |
| `gmax` | Öffnet den Gravitationsbrunnen |
| `rmax` | Nächster Rang |
| `hidden test` | Testmodus: danach befördert jedes <kbd>R</kbd> um einen Rang |
| <kbd>B</kbd> | Testmodus: eine weitere Kugel (höchstens 20) |
| <kbd>H</kbd> | Testmodus: Highscore-Eintrag mit 1 000 000 000 Punkten |
| <kbd>M</kbd> | Testmodus: zeigt die Menge der geladenen Spieldaten (das Original zeigt hier seinen Speicherverbrauch) |

> Wer cheatet, kommt nicht in die Highscore-Liste. Buchstaben, die als Spieltaste belegt sind, lösen dabei auch ihre Funktion aus – beim <kbd>X</kbd> am Ende wird der Tisch gestoßen, wie im Original.

---

## ✨ Features

- 🎯 **Originaltreue:** Physik, Regeln und Darstellung werden gegen aufgezeichnete Spielverläufe geprüft.
- 👥 **1 bis 4 Spieler** nacheinander.
- 🏆 **Highscores**, die erhalten bleiben (Desktop: Datei, Web: Browser-Speicher).
- 🎵 **Titelmusik** aus `PINBALL.MID` per Software-Synthese – klingt auf allen Systemen gleich.
- 🎮 **Controller-Unterstützung** mit Hot-Plug.
- 🤖 **Demo-Modus** (`--demo` bzw. `?demo=1` in der Web-Adresse).
- 🦀 **Eine Codebasis** mit `egui`/OpenGL für Windows, Linux und WebAssembly.

---

## 🛠️ Selbst kompilieren

### Voraussetzungen

* [Rust](https://www.rust-lang.org/) – die passende Version holt `rustup` anhand von [rust-toolchain.toml](rust-toolchain.toml) selbst
* Nur Linux:
  ```bash
  sudo apt-get install pkg-config libasound2-dev libudev-dev libx11-dev libxcursor-dev \
    libxrandr-dev libxi-dev libxinerama-dev libgl1-mesa-dev libwayland-dev libxkbcommon-dev
  ```

### Bauen & Ausführen

```bash
# Desktop (Windows / Linux)
cargo run --release -p pinball-app -- --assets <Ordner-mit-den-Originaldateien>

# Web
cargo install trunk --version 0.22.2 --locked
cd crates/pinball-app
trunk serve --release
```

Der Web-Build landet mit `trunk build --release` in `dist/` und braucht einen Webserver (ein Doppelklick auf `index.html` genügt nicht).

### Tests

```bash
cargo test --workspace
```

Ohne Originaldateien überspringen sich die Tests, die sie brauchen (auch die Golden-Traces). Für den vollen Lauf:

```bash
PB_ASSETS=<entpackter-Ordner> PB_ARCHIVE=<Pfad-zur-7z> cargo test --workspace --release
```

PowerShell: `$env:PB_ASSETS="<Ordner>"; $env:PB_ARCHIVE="<Datei>"; cargo test --workspace --release`

---

## 🗂️ Projektstruktur

| Ordner | Inhalt |
| :--- | :--- |
| `crates/pinball-engine` | Spiellogik: Physik, Komponenten, Regeln, Rendering, Sound-Mixer |
| `crates/pinball-assets` | Originaldateien lesen und prüfen (`.DAT`, `.WAV`, Ressourcen, `.7z`/`.zip`) |
| `crates/pinball-platform` | Schnittstellen für Zeit, Speicher, Audio und Dateien |
| `crates/pinball-platform-native` | Umsetzung für Windows und Linux |
| `crates/pinball-platform-web` | Umsetzung für den Browser |
| `crates/pinball-app` | Oberfläche, Eingabe, Musik |
| `crates/pinball-sim` | Simulator ohne Fenster und Golden-Trace-Tests |
| `soundfont` | SoundFont für die Musik |
| `tests` | Referenzwerte (nur Zahlen, keine Originaldaten) |
| `docs` | Bildschirmfotos |

---

## 🚢 Pipeline

[GitHub Actions](.github/workflows/build.yml) testet und baut bei jedem Push und Pull Request für Windows, Linux und Web.

* Push auf `main` → Web-Version wird auf **GitHub Pages** veröffentlicht (einmalig unter *Settings → Pages* die Quelle „GitHub Actions“ wählen).
* Tag `v*` (z. B. `v0.1.0`) → **GitHub Release** mit allen Paketen.

---

## ⚖️ Lizenz & Rechtlicher Hinweis

PinballForge ist ein Fan- und Erhaltungsprojekt ohne Verbindung zu Microsoft, Maxis oder Cinematronics. Alle Markennamen und Originaldaten gehören den jeweiligen Rechteinhabern.

Die SoundFont `TimGM6mb.sf2` von Tim Brechbill steht unter der GNU GPL 2 – siehe [soundfont/LIZENZ.txt](soundfont/LIZENZ.txt).
