use std::{cell::Cell, ffi::OsStr, rc::Rc};

use gtk::{gio, glib};

macro_rules! samples {
    ($id:expr; $($name:literal),+) => {
        match $id {
            $($name => Some(include_bytes!(concat!("../assets/sounds/tap_", $name, ".wav"))),)+
            _ => None,
        }
    };
}

pub fn sample(id: &str) -> Option<&'static [u8]> {
    samples!(id; "blip", "boop", "chirp", "clack", "click", "coin", "pew", "pop", "quack",
        "snap", "squeak", "thock", "tock", "typewriter", "wood")
}

#[derive(Default)]
pub struct Player(Rc<Cell<bool>>);

impl Player {
    pub fn play(&self, id: &str) {
        let Some(wav) = sample(id).filter(|_| !self.0.get()) else {
            return;
        };
        let args = [
            "pw-play",
            "--raw",
            "--rate=44100",
            "--channels=1",
            "--format=s16",
            "-",
        ];
        let Ok(child) = gio::Subprocess::newv(
            &args.map(OsStr::new),
            gio::SubprocessFlags::STDIN_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
        ) else {
            return;
        };
        self.0.set(true);
        let busy = self.0.clone();
        // The bundled WAVs all use the same canonical PCM header.
        child.communicate_async(
            Some(&glib::Bytes::from_static(&wav[44..])),
            gio::Cancellable::NONE,
            move |_| busy.set(false),
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample_matches_pipewire_pcm_format() {
        let wav = super::sample("thock").unwrap();
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(&wav[22..28], &[1, 0, 0x44, 0xac, 0, 0]);
        assert_eq!(&wav[34..36], &[16, 0]);
    }
}
