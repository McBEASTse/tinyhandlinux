#!/bin/sh
set -eu

die() { printf 'tinyhandlinux: %s\n' "$*" >&2; exit 1; }
[ "$(id -u)" != 0 ] || die 'Run this uninstaller as your user, not with sudo.'

case ${XDG_CONFIG_HOME:-} in
    /*) config_home=$XDG_CONFIG_HOME ;;
    *)  config_home=$HOME/.config ;;
esac

unit=$config_home/systemd/user/tinyhandlinux.service
reload=no
if [ -e "$unit" ] || [ -L "$unit" ]; then
    fragment=$(systemctl --user show -p FragmentPath --value tinyhandlinux.service) ||
        die 'No systemd user manager. Run this from your Hyprland session.'
    # Stop the local unit, not a pacman unit that might currently be loaded.
    if [ "$fragment" = "$unit" ] || { [ ! -L "$unit" ] && [ "$fragment" -ef "$unit" ]; }; then
        systemctl --user stop tinyhandlinux.service
    fi
    reload=yes
fi

rm -f -- "$HOME/.local/bin/tinyhandlinux" "$unit"
if [ "$reload" = yes ]; then
    systemctl --user daemon-reload
fi
printf '%s\n' 'TinyHandLinux user installation removed. Settings and saved choices were kept.'
