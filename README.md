# TinyHand for Hyprland

A toy hand on a stick that points at things on your screen. This Rust port of [TinyHand for macOS](https://github.com/nilbuild/tinyhand) uses GTK4 and Wayland layer-shell.

| Default | Action |
|---|---|
| `Super+H` in the quick-start example | Start TinyHand and show the hand / stop TinyHand |
| Left click | Tap without clicking the app behind |
| Left drag | Draw |
| `Super` + drag | Draw an arrowhead at the end of the stroke |
| `Ctrl+Alt+X` | Clear the drawing |
| `Escape` | Clear and hide the overlay |
| `Ctrl+Alt+P` | Toggle click-through; drawings stay visible, the hand and toolbar hide |

The bottom toolbar offers all 36 original hands, the laser dot, sound toggle, clear and exit. The overlay takes keyboard focus when active so its local shortcuts work. Click-through hands keyboard and pointer input back to the desktop; use the global shortcut to return. Move the mouse before clicking if the compositor hasn't moved pointer focus back to the overlay yet. Hyprland bindings that already use `Super` with the mouse may take priority over the arrow modifier; use a different `keys.arrow` if needed.

## Install on Arch Linux

Replace `OWNER` with the GitHub owner of this repository. Run the installer as your normal user; only the dependency installation needs `sudo`.

```sh
sudo pacman -S --needed git base-devel rust gtk4 gtk4-layer-shell
git clone https://github.com/OWNER/TinyHandLinux.git
cd TinyHandLinux
./install.sh
```

The installer builds the release and installs `~/.local/bin/tinyhand` and a `tinyhand.service` user unit. It leaves your configuration files alone. Run `./install.sh` again to upgrade an existing checkout after pulling new code.

From a terminal **inside Hyprland**, try `~/.local/bin/tinyhand service-toggle`. It starts the service and shows the hand. Run it again to stop the running service. If you just hid the hand with Escape or the toolbar, the next shortcut shows it again.

Add **one** binding with an unused key to your Hyprland configuration:

**`hyprland.conf`**

```ini
bind = SUPER, H, exec, ~/.local/bin/tinyhand service-toggle
```

**`hyprland.lua`**

```lua
hl.bind("SUPER + H", hl.dsp.exec_cmd("~/.local/bin/tinyhand service-toggle"))
```

Run `hyprctl reload`. No autostart entry or manual Wayland environment import is needed. Remove the old TinyHand bind if it uses the same key. If the service fails to start, check `journalctl --user -u tinyhand.service -b`.

For click sounds, install `pipewire-audio` for `pw-play` and use a running PipeWire audio session. TinyHand also works without audio.

## Build and test without installing

```sh
cargo test --locked
cargo build --release --locked
```

From Hyprland, run `./target/release/tinyhand`. Press **Escape** to hide it, then **Ctrl+C** in the terminal to stop the process. Keep `GSK_RENDERER` unset for normal use; hand and rod textures are reused across frames.

## User settings and shortcuts

Edit `~/.config/tinyhandlinux-config.toml` (or `$XDG_CONFIG_HOME/tinyhandlinux-config.toml`). Only keys you specify override the built-in defaults. For example:

```toml
style = "laser"
pointer_size = 0.13        # fraction of screen height, 0.08–0.20
ink_color = "#FFCC00"      # a CSS color, or "match"
fade_seconds = 0          # 0 keeps drawings until clear/exit; default 3
hand_sound = false
tap_sound = "thock"

[keys]
toggle = "Super+F8"
arrow = "Shift"
exit = "Escape"
pointer_button = 1        # mouse button for tap and drag: 1 left, 2 middle, 3 right
```

Run `tinyhand --print-config` for all defaults, `tinyhand --check-config` to validate the user's file, and `tinyhand list-styles` for style IDs. Set any keyboard shortcut to `""` to disable it. Tap sounds: `blip`, `boop`, `chirp`, `clack`, `click`, `coin`, `pew`, `pop`, `quack`, `snap`, `squeak`, `thock`, `tock`, `typewriter`, `wood`.

Changes apply when TinyHand restarts. If you prefer to keep every shortcut in one file, generate the Hyprland bindings from `[keys]` below instead of using the manual binding above. The generated toggle uses `service-toggle`; `clear` and `passthrough` work while TinyHand is running.

**`hyprland.lua`:**

```sh
~/.local/bin/tinyhand --bindings lua > ~/.config/hypr/tinyhand-bindings.lua
```

```lua
require("tinyhand-bindings")
```

**`hyprland.conf`:**

```sh
~/.local/bin/tinyhand --bindings conf > ~/.config/hypr/tinyhand-bindings.conf
```

```ini
source = ~/.config/hypr/tinyhand-bindings.conf
```

Validate before regenerating bindings, then run `hyprctl reload`. The default generated toggle is `Ctrl+Alt+H`; change `keys.toggle` to pick another. CLI examples assume `~/.local/bin` is on your `PATH` unless an explicit path is shown.

## Automation

While the daemon or foreground app is running, use `tinyhand on`, `off`, `toggle`, `clear`, `passthrough`, `style <id>` or `sound on|off|toggle` from the same D-Bus session. Plain `toggle` hides the hand without stopping the process; `systemctl --user stop tinyhand.service` always stops the installed service. Existing launcher URLs can also be passed as arguments, for example `tinyhand 'tinyhand://style/laser'`. `tinyhand status` prints JSON including the active style, audio state and available styles. This state is also mirrored to `$XDG_RUNTIME_DIR/tinyhandlinux-state.json` and removed on normal exit. Toolbar choices are temporary; the config selects defaults at startup.

Linux-specific limits: one compositor-selected output; no custom image importer, hand shadow settings, macOS menu bar/settings UI or automatic updater. Click-through uses the configurable toggle rather than the original hold-to-interact or double-Shift gestures. Wayland gives motion events to the underlying app in that mode, so the hand can't follow the cursor.

MIT; see [LICENSE](LICENSE). The two textures are crops of `assets/hand_lavender.png` from the original TinyHand, which also supplied the pointer geometry.
