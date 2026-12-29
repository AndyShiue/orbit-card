# Orbit Card

Orbit Card is an offline desktop app built with Rust and Tauri 2. Enter your *Cell to Singularity* stats to create a shareable PNG. No game installation or account is required.

![Nova’s Research Level 86 progress card showing earnings, event badges, upgrades, modules, and augments](Example.png)

*Generated from [example.json](example.json) using Orbit Card’s built-in symbols.*

## Run the app

Extract the archive for your platform.

| Platform | Launch | Requirements |
| --- | --- | --- |
| Windows | `OrbitCard.exe` | Microsoft Edge WebView2 Runtime |
| Linux | `./orbit-card` | GTK 3, WebKitGTK 4.1, D-Bus and an X11 or Wayland session |
| macOS | `Orbit Card.app` | Choose arm64 for Apple Silicon or x86_64 for Intel |

On **Linux**, GTK automatically selects Wayland or X11. To choose an available backend, run `GDK_BACKEND=wayland ./orbit-card` or `GDK_BACKEND=x11 ./orbit-card`. Native Wayland works without X11.

On Ubuntu 24.04, this command installs the runtime and fonts for Greek letters and Chinese names.

```sh
sudo apt install libwebkit2gtk-4.1-0 libdbus-1-3 fonts-dejavu-core fonts-noto-cjk
```

**macOS** may block downloaded builds because they are ad hoc signed and lack notarization. You can [build locally](#build-from-source).

## Make a card

1. Enter your stats in **Overview**, or select **Use example** to edit the sample. Enter Event Badges as a single total. Earnings accept suffixes and scientific notation such as `4.72e36`.
2. In **Darwinium**, enter each purchased upgrade’s multiplier (for example, `×1.25`) and leave the rest blank. Select your modules and Primary Sim augments.
3. In **Logits**, select your Primary Sim augments and enter the **Simulation Speed** multiplier under **Customize**.
4. Choose **Export PNG** to share the card. Choose **Save data** to keep an editable JSON copy you can reopen on any platform.

Cards always show the full catalog in shop order. Unowned items appear dimmed, and blank upgrades show ×1.00. **Select all** and **Deselect all** apply only to the current search results.

Orbit Card multiplies the selected augment bonuses for each stat. Upgrades, modules and Customize stay separate. If your game shows a different total, type it above the grid. Clear it to restore automatic calculation.

## Custom artwork

You can [replace the built-in symbols with your own PNGs](assets/ARTWORK.md). Exported cards include your chosen artwork. Saved JSON contains only progress data.

On **macOS**, the app creates `~/Library/Application Support/OrbitCard/assets/icons` by default. In Finder, press **Shift–Command–G** and paste the path shown in **Overview → Custom artwork**. An existing `assets/icons` folder beside `Orbit Card.app` takes priority when the app can access it.

## Saved progress

Orbit Card keeps the latest valid draft in `draft.json`. Save a separate copy before starting a new card.

| Platform | Default folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\OrbitCard` |
| Linux | `$XDG_DATA_HOME/OrbitCard` or `~/.local/share/OrbitCard` |
| macOS | `~/Library/Application Support/OrbitCard` |

For portable storage, create a writable `OrbitCardData` folder beside the executable or `Orbit Card.app` before launch. It takes priority over the default folder.

## Command-line export

Run the command for your platform from the extracted folder. It replaces the output PNG on success. The Rust renderer runs without starting Tauri or opening a window. Linux still needs the runtime libraries, even without a display.

```powershell
# Windows PowerShell. The pipe waits for the app to finish.
.\OrbitCard.exe --render example.json progress.png | Out-Null
```

```sh
# Linux
./orbit-card --render example.json progress.png

# macOS
"./Orbit Card.app/Contents/MacOS/orbit-card" --render example.json progress.png
```

## Build from source

Install stable Rust with Cargo and the tools for your platform. Cargo embeds the HTML, CSS and JavaScript from `ui/` using `tauri.conf.json`. No Node.js, frontend server or Tauri CLI is required.

- **Windows** — Use the MSVC toolchain, Visual Studio C++ Build Tools and the Windows SDK.
- **Linux** — On Ubuntu 24.04, run `sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev libx11-dev libdbus-1-dev fonts-dejavu-core fonts-noto-cjk`.
- **macOS** — Install Apple’s Command Line Tools with `xcode-select --install`.

```sh
cargo build --locked --release
cargo run --locked --release
```

Builds in `target/debug`, `target/release` and `dist` use the project’s `assets/icons` unless an adjacent `assets/icons` folder exists. Git ignores these private images.

To create a shareable archive in `dist/` using only the built-in symbols, run `.\scripts\package.ps1` on Windows or `bash scripts/package.sh` on Linux and macOS. The **Desktop builds** workflow in GitHub Actions tests and packages all three platforms on demand.

## Add items after a game update

In the source tree, open `assets/catalog.json` and insert each released item where it appears in the shop. Use the English shop name and keep names unique across all four lists. Include only Primary Sim augments. The editor, renderer and tests derive item counts from the catalog.

Use these existing entries as templates.

| Array | Example entry |
| --- | --- |
| `upgrades` | `{ "name": "Ocean Boost", "sprite": "ocean" }` |
| `modules` | `{ "name": "Alpha", "letter": "Α", "base": "#a1b4c8", "effects": ["primordial", "entropy_tap"] }` |
| `darwinium` | `{ "name": "Angler Fish", "sprite": "angler_fish", "stat": "Entropy", "bonus": 25 }` |
| `logits` | `{ "name": "Bacteriophage", "sprite": "bacteriophage", "stat": "SimulationSpeed", "bonus": 5 }` |

- **Upgrades** use the multiplier entered by the player.
- **Modules** use the Greek letter, base color in `#RRGGBB` and effect icons in display order. Use `entropy_tap` or `idea_tap` to draw a hand with the matching resource icon.
- **Augments** use `Entropy` or `Idea` for Darwinium and `SimulationSpeed` for Logits. Enter `bonus` as a positive whole percentage above the base rate. For example, ×1.25 becomes `25`.

Reuse existing icons where possible. For each new `sprite` or effect, draw an original 64 × 64 symbol in a top-level `<g>` in `assets/symbols.svg`. Match its `id` to the catalog key and add a row for `<id>.png` in [ARTWORK.md](assets/ARTWORK.md). Optional PNG overrides stay in your local `assets/icons/` folder.

Cargo embeds the catalog and symbols at build time. [Run both test suites](#run-tests), then rebuild and open the app with `cargo run --locked --release`.

Select the new items and verify the shop order, icons, ownership counts and bonuses in both the preview and an exported PNG. Extra upgrade or module rows make the card taller, while extra augment rows reduce tile height. Check that long names still fit.

## Run tests

The unit and rendering tests run without a display.

```sh
cargo test --locked --release --lib
```

In a desktop session on Windows, Linux or macOS, run the editor check separately. It opens a hidden Tauri window, edits a temporary draft, reopens the saved card and verifies the exported PNG. Cargo starts this check on the main thread so it works with macOS AppKit.

```sh
cargo test --locked --release --bin orbit-card
```

On Linux, you can select either display backend when it is available.

```sh
GDK_BACKEND=x11 cargo test --locked --release --bin orbit-card
GDK_BACKEND=wayland cargo test --locked --release --bin orbit-card
```

## License and credits

Orbit Card’s original code, documentation and artwork are dedicated to the public domain under [CC0 1.0 Universal](LICENSE).

Third-party components retain their own licenses. Space Grotesk is distributed under the SIL Open Font License 1.1. See `assets/OFL.txt` in the source tree or `OFL.txt` in the app archive.

Orbit Card is an independent fan project unaffiliated with Computer Lunch. It includes no game artwork.
