use std::{env, fs, io, path::PathBuf};

use gtk::glib;
use serde::{Deserialize, Serialize};

use crate::config::{Config, PointerSide};

#[derive(Default, Deserialize, Serialize)]
pub struct Preferences {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tap_sound: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pointer_side: Option<PointerSide>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_sound: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ink_color: Option<String>,
}

fn path() -> Option<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .map(|home| home.join("tinyhandlinux/preferences.toml"))
}

impl Preferences {
    pub fn load() -> Self {
        let Some(path) = path() else {
            return Self::default();
        };
        match fs::read_to_string(&path) {
            Ok(text) => match toml::from_str(&text) {
                Ok(preferences) => return preferences,
                Err(err) => eprintln!("tinyhand: cannot read {}: {err}", path.display()),
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => (),
            Err(err) => eprintln!("tinyhand: cannot read {}: {err}", path.display()),
        }
        Self::default()
    }

    pub fn apply(&self, config: &mut Config) {
        if let Some(style) = &self.style
            && crate::hand::style_ids().any(|id| id == style)
        {
            config.style.clone_from(style);
        }
        if let Some(sound) = &self.tap_sound
            && crate::sound::sample(sound).is_some()
        {
            config.tap_sound.clone_from(sound);
        }
        if let Some(side) = self.pointer_side {
            config.pointer_side = side;
        }
        if let Some(sound) = self.hand_sound {
            config.hand_sound = sound;
        }
        if let Some(color) = &self.ink_color
            && crate::config::valid_ink_color(color)
        {
            config.ink_color.clone_from(color);
        }
    }

    pub fn save(&self) -> crate::Result {
        let path = path().ok_or("XDG_STATE_HOME and HOME are unset")?;
        fs::create_dir_all(path.parent().expect("preferences directory"))?;
        glib::file_set_contents(&path, toml::to_string(self)?.as_bytes())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_values_override_config_without_freezing_other_defaults() {
        let text = r##"style = "laser"
hand_sound = false
ink_color = "#12AB9F"
"##;
        let preferences: Preferences = toml::from_str(text).unwrap();
        let mut config = Config::default();
        config.tap_sound = "wood".into();
        config.style = "robot".into();
        preferences.apply(&mut config);
        assert_eq!(config.style, "laser");
        assert!(!config.hand_sound);
        assert_eq!(config.ink_color, "#12AB9F");
        assert_eq!(config.tap_sound, "wood");
        assert_eq!(config.pointer_side, PointerSide::Right);
        assert!(!toml::to_string(&preferences).unwrap().contains("tap_sound"));
    }

    #[test]
    fn unavailable_saved_styles_and_sounds_do_not_override_config() {
        let preferences: Preferences =
            toml::from_str("style = 'unknown'\ntap_sound = 'unknown'\nink_color = '#nope'\n")
                .unwrap();
        let mut config = Config::default();
        preferences.apply(&mut config);
        assert_eq!(config.style, "lavender");
        assert_eq!(config.tap_sound, "thock");
        assert_eq!(config.ink_color, "match");
    }
}
