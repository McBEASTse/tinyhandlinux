#!/bin/sh
set -eu

die() { printf 'tinyhandlinux: %s\n' "$*" >&2; exit 1; }
[ "$(id -u)" != 0 ] || die 'Run this installer as your user, not with sudo.'
cd "$(dirname "$0")"

if ! command -v cargo >/dev/null || ! command -v pkg-config >/dev/null ||
   ! pkg-config --exists 'gtk4 >= 4.14' 'gtk4-layer-shell-0 >= 1.3' gstreamer-1.0; then
    die 'On Arch, install dependencies: sudo pacman -S --needed base-devel rust gtk4 gtk4-layer-shell gstreamer'
fi
systemctl --user show-environment >/dev/null ||
    die 'No systemd user manager. Run this from your Hyprland session.'

case ${XDG_CONFIG_HOME:-} in
    /*) config_home=$XDG_CONFIG_HOME ;;
    *)  config_home=$HOME/.config ;;
esac

cargo build --release --locked --target-dir target
target/release/tinyhandlinux --check-config
install -Dm755 target/release/tinyhandlinux "$HOME/.local/bin/tinyhandlinux"
install -d "$config_home/systemd/user"
sed 's|^ExecStart=/usr/bin/|ExecStart=%h/.local/bin/|' systemd/tinyhandlinux.service \
    > "$config_home/systemd/user/tinyhandlinux.service"
systemctl --user daemon-reload
systemctl --user try-restart tinyhandlinux.service

cat <<'EOF'
TinyHand installed. To show it now from a Hyprland terminal:
  ~/.local/bin/tinyhandlinux service-toggle

Add to hyprland.conf:
  bind = SUPER, H, exec, ~/.local/bin/tinyhandlinux service-toggle
Or to hyprland.lua:
  hl.bind("SUPER + H", hl.dsp.exec_cmd("~/.local/bin/tinyhandlinux service-toggle"))
Then run: hyprctl reload
EOF
