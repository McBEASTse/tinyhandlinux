use std::{cell::OnceCell, sync::mpsc, thread};

use gstreamer::{self as gst, prelude::*};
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
pub struct Player(OnceCell<Option<mpsc::Sender<Job>>>);

enum Job {
    Prepare(&'static str),
    Tap,
    Stop,
    Ended(u64, gst::Seqnum),
    Failed(u64, String),
    Quit,
}

impl Player {
    pub fn prepare(&self, id: &'static str) {
        self.0.get_or_init(|| {
            let (tx, rx) = mpsc::channel();
            let events = tx.clone();
            match thread::Builder::new()
                .name("tinyhand-audio".into())
                .spawn(move || {
                    if let Err(err) = audio_worker(rx, events) {
                        eprintln!("tinyhand: audio unavailable: {err}");
                    }
                }) {
                Ok(_) => Some(tx),
                Err(err) => {
                    eprintln!("tinyhand: cannot start audio worker: {err}");
                    None
                }
            }
        });
        self.send(Job::Prepare(id));
    }

    pub fn play(&self) {
        self.send(Job::Tap);
    }

    pub fn stop(&self) {
        self.send(Job::Stop);
    }

    fn send(&self, job: Job) {
        if let Some(Some(tx)) = self.0.get() {
            let _ = tx.send(job);
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Job::Quit);
    }
}

struct Clip {
    pipeline: gst::Pipeline,
    seeking: Option<gst::Seqnum>,
    playing: bool,
}

impl Clip {
    fn new(wav: &'static [u8], sink: &str) -> crate::Result<Self> {
        let pipeline = gst::parse::launch(&format!(
            "giostreamsrc name=source ! wavparse name=parser ! audioconvert ! audioresample ! {sink}"
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| "expected an audio pipeline")?;
        let input = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(wav));
        pipeline
            .by_name("source")
            .expect("audio source")
            .set_property("stream", &input);
        let parser = pipeline.by_name("parser").expect("WAV parser");
        parser
            .static_pad("src")
            .expect("WAV parser source pad")
            .add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, |pad, info| {
                if let Some(event) = info.event_mut()
                    && event.type_() == gst::EventType::Eos
                    && let Some(segment) = pad.sticky_event::<gst::event::Segment>(0)
                {
                    // wavparse creates a fresh EOS seqnum; tie it to the seek that played it.
                    event.make_mut().set_seqnum(segment.seqnum());
                }
                gst::PadProbeReturn::Ok
            });
        Ok(Self {
            pipeline,
            seeking: None,
            playing: false,
        })
    }

    fn prepare(&self) -> crate::Result {
        self.pipeline.set_state(gst::State::Paused)?;
        let (result, state, _) = self.pipeline.state(gst::ClockTime::from_seconds(2));
        result?;
        if state != gst::State::Paused {
            return Err("audio preroll timed out".into());
        }
        Ok(())
    }

    fn rewind(&mut self) -> crate::Result {
        let seek = gst::event::Seek::new(
            1.0,
            gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
            gst::SeekType::Set,
            gst::ClockTime::ZERO,
            gst::SeekType::None,
            gst::ClockTime::NONE,
        );
        let seq = seek.seqnum();
        if !self.pipeline.send_event(seek) {
            return Err("could not rewind tap audio".into());
        }
        self.seeking = Some(seq);
        Ok(())
    }

    fn play(&mut self) -> crate::Result {
        if self.playing {
            // A flushing seek discards queued samples instead of waiting for the old tap.
            self.rewind()?;
        }
        self.pipeline.set_state(gst::State::Playing)?;
        self.playing = true;
        Ok(())
    }

    fn ended(&mut self, seq: gst::Seqnum) -> crate::Result {
        if self.playing && self.seeking.is_none_or(|expected| expected == seq) {
            self.pipeline.set_state(gst::State::Paused)?;
            self.playing = false;
            self.rewind()?;
        }
        Ok(())
    }
}

impl Drop for Clip {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

fn audio_worker(rx: mpsc::Receiver<Job>, events: mpsc::Sender<Job>) -> crate::Result {
    gst::init()?;
    let mut clip = None::<Clip>;
    let mut selected = None;
    let mut generation = 0;
    while let Ok(job) = rx.recv() {
        let result = match job {
            Job::Prepare(id) if selected != Some(id) => {
                selected = Some(id);
                generation += 1;
                clip = None;
                let events = events.clone();
                let current = generation;
                (|| {
                    let wav = sample(id).ok_or("unknown tap sound")?;
                    let prepared = Clip::new(wav, "pulsesink latency-time=5000 buffer-time=20000")?;
                    prepared
                        .pipeline
                        .bus()
                        .expect("audio bus")
                        .set_sync_handler(move |_, msg| {
                            match msg.view() {
                                gst::MessageView::Eos(_) => {
                                    let _ = events.send(Job::Ended(current, msg.seqnum()));
                                }
                                gst::MessageView::Error(err) => {
                                    let _ =
                                        events.send(Job::Failed(current, err.error().to_string()));
                                }
                                _ => (),
                            }
                            gst::BusSyncReply::Drop
                        });
                    prepared.prepare()?;
                    clip = Some(prepared);
                    Ok(())
                })()
            }
            Job::Tap => clip.as_mut().map_or(Ok(()), Clip::play),
            Job::Ended(current, seq) if current == generation => {
                clip.as_mut().map_or(Ok(()), |clip| clip.ended(seq))
            }
            Job::Failed(current, err) if current == generation && clip.is_some() => Err(err.into()),
            Job::Stop => {
                selected = None;
                clip = None;
                Ok(())
            }
            Job::Quit => break,
            _ => Ok(()),
        };
        if let Err(err) = result {
            eprintln!("tinyhand: audio unavailable: {err}");
            clip = None;
        }
    }
    Ok(())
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

    #[test]
    fn prerolls_and_restarts_audio_through_a_real_pipeline() {
        use super::*;
        gst::init().unwrap();
        // Test machines without the optional GStreamer plugins can still run the other tests.
        if ["giostreamsrc", "wavparse", "audioconvert", "audioresample"]
            .iter()
            .any(|name| gst::ElementFactory::find(name).is_none())
        {
            return;
        }
        let mut clip = Clip::new(sample("coin").unwrap(), "fakesink sync=true").unwrap();
        let bus = clip.pipeline.bus().unwrap();
        clip.prepare().unwrap();
        clip.play().unwrap();
        clip.play().unwrap();
        assert!(clip.seeking.is_some());
        let eos = bus
            .timed_pop_filtered(gst::ClockTime::from_seconds(2), &[gst::MessageType::Eos])
            .unwrap();
        clip.ended(eos.seqnum()).unwrap();
        assert!(!clip.playing);
        clip.play().unwrap();
        let eos = bus
            .timed_pop_filtered(gst::ClockTime::from_seconds(2), &[gst::MessageType::Eos])
            .unwrap();
        clip.ended(eos.seqnum()).unwrap();
        assert!(!clip.playing);
    }
}
