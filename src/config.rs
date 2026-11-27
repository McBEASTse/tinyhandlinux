use std::{env, fs, io, path::PathBuf};

use gtk::gdk::{Key, ModifierType as Mods};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub style: String,
    pub pointer_size: f64,
    pub ink_color: String,
    pub fade_seconds: f64,
    pub toolbar: bool,
    pub pointer_side: PointerSide,
    pub scroll_styles: ScrollStyles,
    pub hand_sound: bool,
    #[serde(rename = "laser_sound", skip_serializing)]
    _legacy_laser_sound: bool,
    pub tap_sound: String,
    pub keys: Keys,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            style: "lavender".into(),
            pointer_size: 0.13,
            ink_color: "match".into(),
            fade_seconds: 3.0,
            toolbar: false,
            pointer_side: PointerSide::Right,
            scroll_styles: ScrollStyles::Default,
            hand_sound: true,
            _legacy_laser_sound: false,
            tap_sound: "thock".into(),
            keys: Keys::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PointerSide {
    Right,
    Left,
}

impl PointerSide {
    pub fn label(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Left => "left",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollStyles {
    Inactive,
    Default,
    Invert,
}

impl ScrollStyles {
    pub fn step(self, dy: f64) -> Option<isize> {
        let direction = match self {
            Self::Inactive => return None,
            Self::Default => 1,
            Self::Invert => -1,
        };
        (dy.is_finite() && dy != 0.0).then(|| dy.signum() as isize * direction)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keys {
    pub toggle: String,
    pub clear: String,
    pub exit: String,
    pub arrow: String,
    pub passthrough: String,
    pub pointer_button: u32,
    pub menu_button: Option<u32>,
    pub menu: String,
}

impl Default for Keys {
    fn default() -> Self {
        Self {
            toggle: "Ctrl+Alt+H".into(),
            clear: "c".into(),
            exit: "Escape".into(),
            arrow: "Super".into(),
            passthrough: "Ctrl+Alt+P".into(),
            pointer_button: 1,
            menu_button: None,
            menu: String::new(),
        }
    }
}

impl Keys {
    pub fn menu_button(&self) -> u32 {
        self.menu_button
            .unwrap_or(if self.pointer_button == 3 { 2 } else { 3 })
    }
}

fn path() -> Option<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|dir| dir.join("tinyhandlinux-config.toml"))
}

impl Config {
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        let Some(path) = path() else {
            return Ok(Self::default());
        };
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(format!("{}: {err}", path.display()).into()),
        };
        Self::parse(&text).map_err(|err| format!("{}: {err}", path.display()).into())
    }

    fn parse(text: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let config: Self = toml::from_str(text)?;
        if !crate::hand::style_ids().any(|id| id == config.style) {
            return Err(format!("unknown style: {}", config.style).into());
        }
        if !(0.08..=0.20).contains(&config.pointer_size) {
            return Err("pointer_size must be between 0.08 and 0.20".into());
        }
        if !(0.0..=300.0).contains(&config.fade_seconds) {
            return Err("fade_seconds must be between 0 and 300 (0 keeps ink)".into());
        }
        if !valid_ink_color(&config.ink_color) {
            return Err("ink_color must be 'match' or a CSS color".into());
        }
        if crate::sound::sample(&config.tap_sound).is_none() {
            return Err(format!("unknown tap_sound: {}", config.tap_sound).into());
        }
        if !(1..=32).contains(&config.keys.pointer_button) {
            return Err("keys.pointer_button must be a GTK mouse button number (1–32)".into());
        }
        let menu_button = config.keys.menu_button();
        if menu_button > 32 {
            return Err(
                "keys.menu_button must be 0 (disabled) or a GTK mouse button number (1–32)".into(),
            );
        }
        if !config.toolbar && menu_button == config.keys.pointer_button {
            return Err("keys.menu_button and keys.pointer_button must differ".into());
        }
        let binds = [
            Shortcut::parse(&config.keys.toggle)?,
            Shortcut::parse(&config.keys.clear)?,
            Shortcut::parse(&config.keys.exit)?,
            Shortcut::parse(&config.keys.passthrough)?,
            Shortcut::parse(&config.keys.menu)?,
        ];
        for (i, bind) in binds.iter().enumerate() {
            if bind.is_some() && binds[..i].contains(bind) {
                return Err("two actions use the same shortcut".into());
            }
        }
        if !config.keys.arrow.is_empty() && modifier(&config.keys.arrow).is_none() {
            return Err(
                "keys.arrow must be one modifier (Shift, Ctrl, Alt, Super) or empty".into(),
            );
        }
        Ok(config)
    }

    pub fn bindings(&self, lua: bool) -> Result<String, Box<dyn std::error::Error>> {
        let mut output =
            String::from("# Generated by tinyhandlinux; edit tinyhandlinux-config.toml instead.\n");
        if lua {
            output.replace_range(..1, "--");
        }
        for (value, command) in [
            (&self.keys.toggle, "service-toggle"),
            (&self.keys.clear, "clear"),
            (&self.keys.passthrough, "passthrough"),
        ] {
            let Some(bind) = Shortcut::parse(value)? else {
                continue;
            };
            // A bare local clear key must not swallow typing in other apps.
            if command == "clear" && bind.mods.is_empty() {
                continue;
            }
            let mut keys = Vec::new();
            for (name, mask) in [
                ("CTRL", Mods::CONTROL_MASK),
                ("ALT", Mods::ALT_MASK),
                ("SHIFT", Mods::SHIFT_MASK),
                ("SUPER", Mods::SUPER_MASK),
            ] {
                if bind.mods.contains(mask) {
                    keys.push(name);
                }
            }
            let key = bind.key.name().expect("validated GDK key").to_string();
            if lua {
                keys.push(&key);
                output.push_str(&format!(
                    "hl.bind(\"{}\", hl.dsp.exec_cmd(\"tinyhandlinux {command}\"))\n",
                    keys.join(" + ")
                ));
            } else {
                output.push_str(&format!(
                    "bind = {}, {key}, exec, tinyhandlinux {command}\n",
                    keys.join(" ")
                ));
            }
        }
        Ok(output)
    }
}

pub fn valid_ink_color(value: &str) -> bool {
    value == "match" || gtk::gdk::RGBA::parse(value).is_ok()
}

pub fn modifier(text: &str) -> Option<Mods> {
    match text.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(Mods::CONTROL_MASK),
        "alt" => Some(Mods::ALT_MASK),
        "shift" => Some(Mods::SHIFT_MASK),
        "super" => Some(Mods::SUPER_MASK),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    key: Key,
    mods: Mods,
}

impl Shortcut {
    pub fn parse(text: &str) -> Result<Option<Self>, String> {
        if text.is_empty() {
            return Ok(None);
        }
        let invalid = || format!("invalid shortcut: {text}");
        let mut parts = text.split('+').map(str::trim);
        let key = parts.next_back().ok_or_else(invalid)?;
        if key.is_empty() || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
            return Err(invalid());
        }
        let key = Key::from_name(key).ok_or_else(invalid)?.to_lower();
        let mut mods = Mods::empty();
        for name in parts {
            let mask = modifier(name).ok_or_else(invalid)?;
            if mods.contains(mask) {
                return Err(invalid());
            }
            mods |= mask;
        }
        Ok(Some(Self { key, mods }))
    }

    pub fn matches(self, key: Key, mods: Mods) -> bool {
        let mask = Mods::CONTROL_MASK | Mods::ALT_MASK | Mods::SHIFT_MASK | Mods::SUPER_MASK;
        key.to_lower() == self.key && mods & mask == self.mods
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_values_override_only_fields_present() {
        let config =
            Config::parse("hand_sound = false\n[keys]\ntoggle = 'Super+F8'\npointer_button = 3\n")
                .unwrap();
        assert!(!config.hand_sound);
        assert_eq!(config.keys.pointer_button, 3);
        assert_eq!(config.keys.clear, Keys::default().clear);
        assert!(
            config
                .bindings(false)
                .unwrap()
                .contains("SUPER, F8, exec, tinyhandlinux service-toggle")
        );
        assert!(
            config.bindings(true).unwrap().contains(
                r#"hl.bind("SUPER + F8", hl.dsp.exec_cmd("tinyhandlinux service-toggle"))"#
            )
        );
        assert!(Config::parse("[keys]\ntoggle = 'H; exec touch bad'\n").is_err());
        assert!(Config::parse("[keys]\nclear = 'ctrl+alt+h'\n").is_err());
        assert!(Config::parse("[keys]\npointer_button = 0\n").is_err());
    }

    #[test]
    fn clear_defaults_to_local_c_and_can_be_rebound() {
        let defaults = Config::parse("ink_color = '#12AB9F'").unwrap();
        let clear = Shortcut::parse(&defaults.keys.clear).unwrap().unwrap();
        assert!(clear.matches(Key::c, Mods::empty()));
        assert!(
            !defaults
                .bindings(false)
                .unwrap()
                .contains("tinyhandlinux clear")
        );
        assert!(
            !defaults
                .bindings(true)
                .unwrap()
                .contains("tinyhandlinux clear")
        );

        let custom = Config::parse("[keys]\nclear = 'Ctrl+Alt+X'").unwrap();
        assert!(custom.bindings(false).unwrap().contains("CTRL ALT, x,"));
        assert!(Config::parse("ink_color = '#12ZZ9F'").is_err());
    }

    #[test]
    fn menu_does_not_steal_existing_right_button_draw_binding() {
        let defaults = Config::parse("").unwrap();
        assert!(!defaults.toolbar);
        assert_eq!(defaults.keys.menu_button(), 3);
        assert_eq!(defaults.pointer_side, PointerSide::Right);
        let custom = Config::parse("[keys]\npointer_button = 3\nmenu = 'F2'\n").unwrap();
        assert_eq!(custom.keys.menu_button(), 2);
        assert!(Config::parse("[keys]\nmenu_button = 1\n").is_err());
        let disabled = Config::parse("[keys]\nmenu_button = 0\n").unwrap();
        assert_eq!(disabled.keys.menu_button(), 0);
    }

    #[test]
    fn scroll_modes_follow_or_reverse_vertical_direction() {
        assert_eq!(ScrollStyles::Default.step(1.0), Some(1));
        assert_eq!(ScrollStyles::Default.step(-0.5), Some(-1));
        assert_eq!(ScrollStyles::Invert.step(-1.0), Some(1));
        assert_eq!(ScrollStyles::Invert.step(1.0), Some(-1));
        assert_eq!(ScrollStyles::Inactive.step(1.0), None);
        assert_eq!(ScrollStyles::Default.step(0.0), None);
        assert!(Config::parse("scroll_styles = 'backwards'").is_err());
    }
}
