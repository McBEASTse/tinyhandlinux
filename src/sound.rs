use std::{cell::Cell, ffi::OsStr, rc::Rc};

use gtk::{gio, glib};

macro_rules! samples {
    ($($id:literal => $name:literal),+ $(,)?) => {
        &[$(($id, $name, include_bytes!(concat!("../assets/sounds/tap_", $id, ".wav"))),)+]
    };
}

const SAMPLES: &[(&str, &str, &[u8])] = samples! {
    "thock" => "Thock", "click" => "Click", "tock" => "Tock", "clack" => "Clack",
    "typewriter" => "Typewriter", "snap" => "Snap", "wood" => "Wood block",
    "pop" => "Pop", "boop" => "Boop", "blip" => "Blip", "coin" => "Coin",
    "pew" => "Pew", "squeak" => "Squeak", "quack" => "Quack", "chirp" => "Chirp",
};

pub fn choices() -> impl Iterator<Item = (&'static str, &'static str)> {
    SAMPLES.iter().map(|&(id, name, _)| (id, name))
}

pub fn sample(id: &str) -> Option<&'static [u8]> {
    SAMPLES
        .iter()
        .find(|sample| sample.0 == id)
        .map(|sample| sample.2)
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
        assert_eq!(super::choices().count(), 15);
        for (id, _) in super::choices() {
            let wav = super::sample(id).unwrap();
            assert_eq!(&wav[36..40], b"data");
            assert_eq!(&wav[22..28], &[1, 0, 0x44, 0xac, 0, 0]);
            assert_eq!(&wav[34..36], &[16, 0]);
        }
    }
}
