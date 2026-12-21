# wall

A lightweight floating wallpaper picker built with [Tauri v2](https://tauri.app). Browse a directory of images in a compact thumbnail grid, pick one, and set it as your wallpaper — or set one directly from the command line.

## Features

- Floating, always-on-top window (720 × 520, borderless)
- Parallel thumbnail generation with disk cache — near-instant on repeat opens
- Sort by name, date, or file size (ascending/descending)
- Cmd/Ctrl +/- to zoom the grid (2–8 columns)
- Optional recursive scan of subfolders
- hjkl / arrow key navigation
- Lua config (`conf.lua`) — default directory, sort order, column count, window size
- Post-command hook — define a Lua function in `conf.lua` that runs after every wallpaper change
- CLI mode — set a wallpaper from the terminal without opening the GUI
- Esc or ✕ to close

## Platform Support

> **Linux users:** this app is not recommended on Linux. The `wallpaper` crate it relies on has limited backend support and may not work correctly across display servers and desktop environments. Use a dedicated tool instead:
> - [waypaper](https://github.com/anufrievroman/waypaper) — GUI frontend for Wayland backends (swww, swaybg, hyprpaper, etc.)
> - [swww](https://github.com/LGFae/swww), [hyprpaper](https://github.com/hyprwm/hyprpaper), [swaybg](https://github.com/swaywm/swaybg) — Wayland-native setters
> - [feh](https://feh.finalrewind.org), [nitrogen](https://github.com/l3ib/nitrogen) — X11 setters

## Install

Download the latest release for your platform from the [Releases](../../releases) page:

- **macOS** — `.dmg` (arm64 or x86_64)
- **Linux** — `.deb` / `.AppImage` (not recommended — see above)
- **Windows** — `.msi` / `.exe`

## CLI

```bash
wall /path/to/image.jpg     # set wallpaper, no GUI
wall -v /path/to/image.jpg  # verbose (debug) logging
wall -q /path/to/image.jpg  # quiet (errors only)
wall --help                 # print usage
wall --version              # print version
wall                        # open the GUI picker
```

On macOS the binary lives inside the app bundle. To use it as a command, symlink it:

```bash
ln -sf /Applications/wall.app/Contents/MacOS/wallpaper ~/.local/bin/wall
```

## Requirements

- [Rust](https://rustup.rs) (stable)
- [Node.js](https://nodejs.org) + [pnpm](https://pnpm.io)
- Tauri v2 system dependencies — see [Tauri prerequisites](https://tauri.app/start/prerequisites/)

On Linux, a compositor that supports transparent windows is recommended for rounded corners (Hyprland, KWin, Mutter, etc.).

## Development

```bash
pnpm install
pnpm tauri dev        # hot-reload; logs at trace level by default
pnpm tauri dev 2>&1   # pipe Rust output to terminal
```

Useful dev flags:

```bash
TEST=1  pnpm tauri dev   # auto-load ~/Pictures/wallpaper on startup
BENCH=1 pnpm tauri dev   # run thumbnail benchmarks and exit
```

## Build

```bash
pnpm tauri build
```

The release binary is placed in `src-tauri/target/release/` as `wall`. Releases for all platforms are built and published automatically via GitHub Actions on every `v*` tag push.

## Benchmarks

```bash
cd src-tauri
cargo bench
```

Runs a two-phase benchmark: a one-shot stats report (mean, p25/p50/p75, img/s for sequential and parallel generation), then criterion's rigorous confidence-interval measurements. An HTML report is written to `src-tauri/target/criterion/report/index.html`.

## Keyboard Shortcuts

| Key | Action |
|-----|--------|
| `h` / `←` | Select left |
| `l` / `→` | Select right |
| `k` / `↑` | Select up |
| `j` / `↓` | Select down |
| `Enter` / double-click | Set as wallpaper |
| `Cmd`/`Ctrl` + `+` | Fewer, larger thumbnails (zoom in) |
| `Cmd`/`Ctrl` + `-` | More, smaller thumbnails (zoom out) |
| `Esc` | Close |

## Config

Loaded from `~/.config/wallpaper/conf.lua` (macOS: XDG path preferred, falls back to `~/Library/Application Support/wallpaper/conf.lua`). The file must return a Lua table:

```lua
return {
    image_dir      = "/home/user/Pictures/wallpaper",
    order          = "name",   -- name | name_desc | date | date_old | size | size_asc
    number_of_cols = 4,
    subdir         = false,    -- also scan subfolders (hidden files/folders are skipped)
    window_width   = 720,
    window_height  = 520,
    skip_set_wallpaper = false,

    post_command = function(path)
        wall.run({ "wal", "-q", "-n", "-s", "--cols16", "foxify-lighten", "-i", path })
        wall.run({ "sketchybar", "--reload" })
        pcall(wall.run, { "pkill", "-USR1", "-a", "-x", "kitty" }) -- ok if kitty isn't running
    end,
}
```

All fields are optional and fall back to built-in defaults. Changes made in the GUI (directory, sort order, columns, subfolders) persist for the session only — edit `conf.lua` directly to make them permanent.

### Post-command hook

`post_command` receives the absolute path of the newly set image and runs in the background after every wallpaper change, so a slow hook never blocks the UI. If you pick several wallpapers quickly, hooks for the older picks that haven't started yet are skipped.

`wall.run({ program, args... })` runs a command directly, without a shell, so paths need no quoting. It returns stdout, and raises an error if the program is missing, exits non-zero, or runs longer than 30 s. An error stops the hook and is logged with the exit status and stderr (macOS: `~/Library/Logs/com.maot27.wallpaper/`). Wrap a call in `pcall` to tolerate its failure.

Commands get your login shell's `PATH` and locale even when the app is launched from Finder or the Dock, so tools in `~/.local/bin` or `/opt/homebrew/bin` work without absolute paths. `os.execute` is still available if you need a shell.

## Thumbnail Cache

Thumbnails are cached in `~/.cache/wallpaper/thumbnails/`. The cache is self-managing — stale entries (modified source file, entries older than 30 days, or total size over 200 MB) are evicted automatically on startup.

## Tech Stack

- **Backend** — Rust, Tauri v2, rayon, image crate (Lanczos3 resize), mlua (Lua 5.4)
- **Frontend** — TypeScript, Vite
- **Plugins** — tauri-plugin-cli, tauri-plugin-dialog, tauri-plugin-log, tauri-plugin-opener
