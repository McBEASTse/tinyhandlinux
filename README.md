# TinyHand for Hyprland

A toy hand on a stick that points at things on your screen. This Rust port of [TinyHand for macOS](https://github.com/nilbuild/tinyhand) uses GTK4 and Wayland layer-shell. While visible, the overlay receives mouse input instead of the windows behind it; a left click animates the hand without clicking through. The keyboard stays with the current app.

## Build and test on Arch Linux

```sh
sudo pacman -S --needed base-devel rust gtk4 gtk4-layer-shell
cargo test --locked
cargo build --release --locked
```

From a terminal **inside Hyprland**, run `./target/release/tinyhand`. Move the mouse and click: the fingertip should track the pointer and the app underneath should not receive the click. Press **Ctrl+C** in the terminal to exit and check that the regular cursor and clicks are back. The hand and rod textures are built into the executable and reused across frames. GTK selects the renderer; leave `GSK_RENDERER` unset for normal use.

## Run as a user service

```sh
install -Dm755 target/release/tinyhand "$HOME/.local/bin/tinyhand"
install -Dm644 systemd/tinyhand.service "$HOME/.config/systemd/user/tinyhand.service"
systemctl --user daemon-reload
systemctl --user import-environment WAYLAND_DISPLAY
systemctl --user start tinyhand.service
```

The service starts hidden. Try `systemctl --user kill --signal=SIGUSR1 tinyhand.service` twice to show and hide the hand. After installing a new build, run `systemctl --user restart tinyhand.service`. If starting fails, inspect `journalctl --user -u tinyhand.service -b` and check that `WAYLAND_DISPLAY` was imported from a Hyprland terminal, not an SSH shell. To turn TinyHand off regardless of state, run `systemctl --user stop tinyhand.service`.

Add these lines to the Hyprland configuration you use. The autostart hook is for future logins; the `start` command above is enough for the current session.

**`hyprland.lua`:**

```lua
hl.on("hyprland.start", function()
    hl.exec_cmd("systemctl --user import-environment WAYLAND_DISPLAY && systemctl --user start tinyhand.service")
end)
hl.bind("CTRL + ALT + H", hl.dsp.exec_cmd("systemctl --user kill --signal=SIGUSR1 tinyhand.service"))
```

**`hyprland.conf`:**

```ini
exec-once = systemctl --user import-environment WAYLAND_DISPLAY && systemctl --user start tinyhand.service
bind = CTRL ALT, H, exec, systemctl --user kill --signal=SIGUSR1 tinyhand.service
```

One hand on one compositor-selected display for now. Use the same shortcut to exit the overlay; Escape stays with the focused app. Drawing, sound, and multi-monitor tracking aren't implemented.

MIT; see [LICENSE](LICENSE). The two textures are crops of `assets/hand_lavender.png` from the original TinyHand, which also supplied the pointer geometry.
