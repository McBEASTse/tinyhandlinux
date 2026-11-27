# TinyHand for Hyprland

A toy hand on a stick that points at things on your screen. This Rust port of [TinyHand for macOS](https://github.com/nilbuild/tinyhand) uses GTK4 and Wayland layer-shell.

| Default | Action |
|---|---|
| `Ctrl+Alt+H` | Show/hide the overlay |
| Left click | Tap without clicking the app behind |
| Left drag | Draw |
| `Super` + drag | Draw an arrowhead at the end of the stroke |
| `Ctrl+Alt+X` | Clear the drawing |
| `Escape` | Clear and hide the overlay |
| `Ctrl+Alt+P` | Toggle click-through; drawings stay visible, the hand and toolbar hide |

The bottom toolbar offers all 36 original hands, the laser dot, sound toggle, clear and exit. The overlay takes keyboard focus when active so its local shortcuts work. Click-through hands keyboard and pointer input back to the desktop; use the global shortcut to return. Move the mouse before clicking if the compositor hasn't moved pointer focus back to the overlay yet. Hyprland bindings that already use `Super` with the mouse may take priority over the arrow modifier; use a different `keys.arrow` if needed.

## Build and test on Arch Linux

```sh
sudo pacman -S --needed base-devel rust gtk4 gtk4-layer-shell
cargo test --locked
cargo build --release --locked
```

From a terminal **inside Hyprland**, run `./target/release/tinyhand`. Press **Escape** to hide the overlay, then **Ctrl+C** in the terminal to stop the foreground process. Keep `GSK_RENDERER` unset for normal use; hand and rod textures are reused across frames. For tap sounds, install `pipewire-audio` for `pw-play` and use a running PipeWire audio session. TinyHand also works without audio.

## Run as a user service

```sh
install -Dm755 target/release/tinyhand "$HOME/.local/bin/tinyhand"
install -Dm644 systemd/tinyhand.service "$HOME/.config/systemd/user/tinyhand.service"
systemctl --user daemon-reload
systemctl --user import-environment WAYLAND_DISPLAY
systemctl --user start tinyhand.service
```

The service starts hidden. `~/.local/bin/tinyhand toggle` shows/hides it; the previous `SIGUSR1` command still works. After installing a new build, run `systemctl --user restart tinyhand.service`. If starting fails, inspect `journalctl --user -u tinyhand.service -b` and check that `WAYLAND_DISPLAY` was imported from a Hyprland terminal, not an SSH shell. To stop the daemon, run `systemctl --user stop tinyhand.service`.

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

Changes apply when TinyHand restarts. Hyprland owns the global `toggle`, `clear` and `passthrough` shortcuts: generate their bindings and include them in your Hyprland configuration. TinyHand does not edit your Hyprland files. Remove the old manual TinyHand binding if you were using it.

**`hyprland.lua`:**

```sh
~/.local/bin/tinyhand --bindings lua > ~/.config/hypr/tinyhand-bindings.lua
```

```lua
hl.on("hyprland.start", function()
    hl.exec_cmd("systemctl --user import-environment WAYLAND_DISPLAY && systemctl --user start tinyhand.service")
end)
require("tinyhand-bindings")
```

**`hyprland.conf`:**

```sh
~/.local/bin/tinyhand --bindings conf > ~/.config/hypr/tinyhand-bindings.conf
```

```ini
exec-once = systemctl --user import-environment WAYLAND_DISPLAY && systemctl --user start tinyhand.service
source = ~/.config/hypr/tinyhand-bindings.conf
```

Validate before regenerating bindings, then `hyprctl reload`. The autostart hook is for future logins; the `start` command above is enough for the current session. CLI examples assume `~/.local/bin` is on your `PATH` unless an explicit path is shown.

## Automation

While the daemon or foreground app is running, use `tinyhand on`, `off`, `toggle`, `clear`, `passthrough`, `style <id>` or `sound on|off|toggle` from the same D-Bus session. Existing launcher URLs can also be passed as arguments, for example `tinyhand 'tinyhand://style/laser'`. `tinyhand status` prints JSON including the active style, audio state and available styles. This state is also mirrored to `$XDG_RUNTIME_DIR/tinyhandlinux-state.json` and removed on normal exit. Toolbar choices are temporary; the config selects defaults at startup.

Linux-specific limits: one compositor-selected output; no custom image importer, hand shadow settings, macOS menu bar/settings UI or automatic updater. Click-through uses the configurable toggle rather than the original hold-to-interact or double-Shift gestures. Wayland gives motion events to the underlying app in that mode, so the hand can't follow the cursor.

MIT; see [LICENSE](LICENSE). The two textures are crops of `assets/hand_lavender.png` from the original TinyHand, which also supplied the pointer geometry.
