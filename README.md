# TinyHandLinux for Hyprland

A toy hand on a stick that points at things on your screen. TinyHandLinux is a Rust fork of the original [TinyHand for macOS](https://github.com/nilbuild/tinyhand), now using GTK4 and Wayland layer-shell.

> [!IMPORTANT]
> This is a totally generative AI created thing (AI-slop as you say). I just wanted to create a version for Hyprland running on Arch, with some changes and features I would prefer. All credits to the original creators.

| Default                              | Action                                                                              |
| ------------------------------------ | ----------------------------------------------------------------------------------- |
| `Super+H` in the quick-start example | Start TinyHand and show the hand / stop TinyHand                                    |
| Left click                           | Tap without clicking the app behind; the sound plays on release                     |
| Left drag                            | Draw silently; the hand holds its fully pressed pose until release, then eases back |
| Right click                          | Open the menu next to the pointer, or close it                                      |
| Scroll down / up                     | Next / previous hand                                                                |
| `Super` + drag                       | Draw an arrowhead at the end of the stroke                                          |
| `C`                                  | Clear drawings while TinyHand is active                                             |
| `Escape`                             | Clear and hide the overlay                                                          |
| `Ctrl+Alt+P`                         | Toggle click-through; drawings stay visible, the hand and toolbar hide              |

The menu is hidden by default. Right-click to open it, then right-click again or choose **Hide** to close just the menu. It offers all 36 original hands, the laser dot, all 15 original tap sounds, mute, pointer side, clear and exit. Hands and the laser share the selected sound and mute setting. Sound plays on release after a tap, not while drawing or when choosing a sound. A new tap interrupts the previous sound and restarts it. Choose **From right** or **From left** to switch sides; the hand is mirrored on the left and its fingertip stays at the pointer. Set `toolbar = true` to keep the menu at the bottom instead.

Open **Ink color** to choose **Match pointer**, one of 24 named colors, or your own `#RRGGBB` hex color. Type the code and press **Enter** or click **Apply**. The new color affects only new strokes.

The wheel cycles through hand styles and wraps at both ends. From the laser dot, the wheel returns to the first hand (down) or last hand (up). Select the laser again in the menu.

The overlay takes keyboard focus when active so its local shortcuts work. Click-through returns keyboard and pointer input to the desktop; use the global shortcut to return. Move the mouse before clicking if the compositor hasn't moved pointer focus back to the overlay yet. Hyprland bindings that already use `Super` with the mouse may take priority over the arrow modifier; use a different `keys.arrow` if needed.

## Install on Arch Linux

For a prebuilt Arch package or to publish the AUR recipes, see the [Arch packaging guide](PACKAGING.md). To build from a checkout, run the installer as your normal user; only the dependency installation needs `sudo`.

```sh
sudo pacman -Syu --needed base-devel rust gtk4 gtk4-layer-shell gstreamer
./install.sh
```

Run `./install.sh` from the repository root. It builds the release and installs `~/.local/bin/tinyhandlinux` and a `tinyhandlinux.service` user unit. It leaves your configuration files alone. Run it again to upgrade an existing checkout. If you are switching from the old `tinyhand` command or between installation methods, [check which files to keep](PACKAGING.md#migrating-from-the-old-command-or-a-user-install).

To undo `./install.sh`, run `./uninstall.sh` as your normal user from a Hyprland terminal. It stops the local service and removes its unit and executable. Your settings, saved choices and manually added Hyprland bindings are left alone. Use pacman to remove an AUR installation instead.

From a terminal **inside Hyprland**, run `tinyhandlinux service-toggle`. It starts the service and shows the hand. Run it again to stop the running service. If you just hid the hand with Escape or the toolbar, the next shortcut shows it again. If using `./install.sh` and `~/.local/bin` is missing from your session's `PATH`, use `~/.local/bin/tinyhandlinux` in the terminal and in the bindings below.

Add **one** binding with an unused key to your Hyprland configuration:

**`hyprland.conf`**

```ini
bind = SUPER, H, exec, tinyhandlinux service-toggle
```

**`hyprland.lua`**

```lua
hl.bind("SUPER + H", hl.dsp.exec_cmd("tinyhandlinux service-toggle"))
```

Run `hyprctl reload`. No autostart entry or manual Wayland environment import is needed. Remove the old TinyHand bind if it uses the same key. If the service fails to start, check `journalctl --user -u tinyhandlinux.service -b`.

For tap sounds on a PipeWire system, use its PulseAudio-compatible service and install these packages:

```sh
sudo pacman -S --needed pipewire-pulse gst-plugins-good
```

TinyHand prepares the selected clip when the hand becomes visible, so it does not launch a player on each tap. A native PulseAudio session works too; keep it instead of installing `pipewire-pulse`. TinyHand also works without the audio plugin.

## Build and test without installing

```sh
cargo test --locked
cargo build --release --locked
```

From Hyprland, run `./target/release/tinyhandlinux`. Press **Escape** to hide it, then **Ctrl+C** in the terminal to stop the process. Keep `GSK_RENDERER` unset for normal use; hand and rod textures are reused across frames.

## User settings and shortcuts

Edit `~/.config/tinyhandlinux-config.toml` (or `$XDG_CONFIG_HOME/tinyhandlinux-config.toml`). For example, to pin the toolbar, change the defaults and rebind Clear:

```toml
toolbar = true
pointer_side = "left"
scroll_styles = "invert"
tap_sound = "wood"
ink_color = "#FFCC00"

[keys]
toggle = "Super+F8"
arrow = "Shift"
clear = "Ctrl+Alt+X"
```

### Appearance and sound

| Setting         | Default      | Accepted values                                                                                                                   |
| --------------- | ------------ | --------------------------------------------------------------------------------------------------------------------------------- |
| `style`         | `"lavender"` | A style ID from `tinyhandlinux list-styles`, including `"laser"`                                                                  |
| `pointer_size`  | `0.13`       | Fraction of screen height, from `0.08` to `0.20`                                                                                  |
| `ink_color`     | `"match"`    | Match the pointer, or set a color such as `"#FFCC00"`; existing CSS color values still work                                       |
| `fade_seconds`  | `3.0`        | Fade delay, from `0` to `300` seconds; `0` keeps drawings until clear or exit                                                     |
| `toolbar`       | `false`      | `true` pins the menu at the bottom; `false` lets you open it at the pointer                                                       |
| `pointer_side`  | `"right"`    | `"right"` or `"left"`; does not change the laser dot                                                                              |
| `scroll_styles` | `"default"`  | `"default"`: down goes to next and up to previous; `"invert"` reverses both; `"inactive"` disables cycling                        |
| `hand_sound`    | `true`       | Play tap sounds with hands and the laser                                                                                          |
| `tap_sound`     | `"thock"`    | `thock`, `click`, `tock`, `clack`, `typewriter`, `snap`, `wood`, `pop`, `boop`, `blip`, `coin`, `pew`, `squeak`, `quack`, `chirp` |

### `[keys]`

| Setting          | Default                                | Action                                                                                                       |
| ---------------- | -------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| `toggle`         | `"Ctrl+Alt+H"`                         | Start or stop TinyHand with a generated Hyprland binding                                                     |
| `clear`          | `"c"`                                  | Clear drawings. The default is local; a shortcut with a modifier can also be generated as a Hyprland binding |
| `exit`           | `"Escape"`                             | Clear and hide the overlay                                                                                   |
| `arrow`          | `"Super"`                              | One modifier (`Shift`, `Ctrl`, `Alt`, or `Super`) for arrowheads                                             |
| `passthrough`    | `"Ctrl+Alt+P"`                         | Toggle click-through with a generated Hyprland binding                                                       |
| `pointer_button` | `1`                                    | GTK mouse button for tapping and drawing, `1`–`32`                                                           |
| `menu_button`    | `3`, or `2` if `pointer_button` is `3` | GTK mouse button for opening and closing the floating menu; `0` disables it                                  |
| `menu`           | `""`                                   | Optional local shortcut for the floating menu, for example `"F2"`                                            |

Mouse button numbers `1`, `2` and `3` are left, middle and right. When the menu is not pinned, its mouse button cannot be the same as the drawing button. Omitting `menu_button` chooses an unused right or middle button automatically. If you copied the explicit value from `--print-config`, remove or change it when rebinding the drawing button to the same button. Set a keyboard shortcut to `""` to disable it.

Run `tinyhandlinux --print-config` to print a starting configuration and `tinyhandlinux --check-config` to validate your file.

### Saved choices

Changes to the pointer style, tap sound, mute, pointer side and ink color are saved as soon as you make them. They survive exiting TinyHand and rebooting. Precedence is **saved choice → user configuration → built-in default**, independently for each setting. The file is `${XDG_STATE_HOME:-$HOME/.local/state}/tinyhandlinux/preferences.toml`; the main configuration is never rewritten.

To fall back to the config for a particular setting, stop TinyHand and remove that line from the saved preferences. Remove the whole preferences file to reset all saved choices. The legacy `laser_sound` key is accepted for compatibility but ignored; `hand_sound` controls all tap sounds.

Edits to the main config apply when TinyHand restarts. If you prefer to keep every shortcut in one file, generate the Hyprland bindings from `[keys]` below instead of using the manual binding above. The generated toggle uses `service-toggle`; `clear` and `passthrough` work while TinyHand is running.

**`hyprland.lua`:**

```sh
tinyhandlinux --bindings lua > ~/.config/hypr/tinyhandlinux-bindings.lua
```

```lua
require("tinyhandlinux-bindings")
```

**`hyprland.conf`:**

```sh
tinyhandlinux --bindings conf > ~/.config/hypr/tinyhandlinux-bindings.conf
```

```ini
source = ~/.config/hypr/tinyhandlinux-bindings.conf
```

Validate before regenerating bindings, then run `hyprctl reload`. The default generated toggle is `Ctrl+Alt+H`; change `keys.toggle` to pick another. Generated bindings use `tinyhandlinux` from the session's `PATH`.

## Automation

While the daemon or foreground app is running, use `tinyhandlinux on`, `off`, `toggle`, `clear`, `passthrough`, `style <id>` or `sound on|off|toggle` from the same D-Bus session. Plain `toggle` hides the hand without stopping the process; `systemctl --user stop tinyhandlinux.service` always stops the installed service. The `sound` command controls tap sounds for all styles. Existing launcher URLs can also be passed as arguments, for example `tinyhandlinux 'tinyhand://style/laser'`. `tinyhandlinux status` prints JSON including the active style, selected sound, ink color, pointer side, audio state and available styles. This status file, separate from saved preferences, is mirrored to `$XDG_RUNTIME_DIR/tinyhandlinux-state.json` and removed on normal exit.

Linux-specific limits: one compositor-selected output; no custom image importer, hand shadow settings, macOS menu bar/settings UI or automatic updater. Click-through uses the configurable toggle rather than the original hold-to-interact or double-Shift gestures. Wayland gives motion events to the underlying app in that mode, so the hand can't follow the cursor.

MIT; see [LICENSE](LICENSE). The hand textures and tap sounds come from the original TinyHand, which also supplied the pointer geometry.
