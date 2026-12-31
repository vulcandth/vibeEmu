//! Keep device discovery and stream recovery off the UI and emulation threads.
use super::{Feed, OutputControls};
use crate::{EmuCommand, Speed};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
use vibe_emu_core::{GameBoy, audio_queue::AudioConsumer};

const RETRY: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Playing,
    Fallback,
    Unavailable,
}

#[derive(Clone, Default)]
pub struct Info {
    pub devices: Vec<(String, String)>,
    pub status: Status,
}

enum Request {
    Attach,
    Stop,
    Select(Option<String>),
    Scan,
}

/// A device ID stays selected across an unplug even if playback
/// temporarily falls back to the system default.
pub struct Playback {
    requests: Option<mpsc::Sender<Request>>,
    info: Arc<Mutex<Info>>,
    next_scan: Instant,
}

impl Playback {
    pub fn new(
        native: bool,
        emu: mpsc::Sender<EmuCommand>,
        selected: Option<String>,
        controls: Arc<OutputControls>,
    ) -> Self {
        let info = Arc::new(Mutex::new(Info::default()));
        let requests = native
            .then(|| {
                let (send, receive) = mpsc::channel();
                let worker = Worker {
                    emu,
                    info: info.clone(),
                    controls,
                };
                std::thread::Builder::new()
                    .name("sound output".into())
                    .spawn(move || worker.run(receive, selected))
                    .map_err(|error| {
                        // Offscreen views never request a device. Only an actual
                        // attempt to start the worker can fail here.
                        info.lock().unwrap().status = Status::Unavailable;
                        log::warn!("Cannot start audio: {error}");
                    })
                    .ok()
                    .map(|_| send)
            })
            .flatten();
        Self {
            requests,
            info,
            next_scan: Instant::now(),
        }
    }

    fn send(&self, request: Request) {
        if let Some(sender) = &self.requests {
            let _ = sender.send(request);
        }
    }

    pub fn attach(&self) {
        self.send(Request::Attach)
    }
    pub fn stop(&self) {
        self.send(Request::Stop)
    }
    pub fn select(&self, id: Option<String>) {
        self.send(Request::Select(id))
    }
    pub fn settings(&mut self) -> Info {
        let now = Instant::now();
        if now >= self.next_scan {
            self.next_scan = now + Duration::from_secs(2);
            self.send(Request::Scan);
        }
        self.info.lock().unwrap().clone()
    }
}

/// Attach a device only after CPAL has started it. The emulator thread
/// owns the rate converter. No machine lock is needed in the audio callback.
pub struct Device {
    rate: u32,
    send: mpsc::SyncSender<AudioConsumer>,
    controls: Arc<OutputControls>,
}

impl Device {
    pub fn attach(self, gb: &mut GameBoy) -> Option<Stream> {
        let (playback, queue) = vibe_emu_frontend::audio::Playback::attach(gb, self.rate);
        if self.send.send(queue).is_err() {
            gb.disable_audio();
            return None;
        }
        Some(Stream {
            playback,
            controls: self.controls,
        })
    }
}

pub struct Stream {
    playback: vibe_emu_frontend::audio::Playback,
    controls: Arc<OutputControls>,
}

impl Stream {
    pub fn submit(&mut self, speed: Speed, tone: Option<u8>) {
        if self.controls.silent() {
            self.playback.discard();
        } else {
            self.playback
                .submit(speed, self.controls.fast_forward(), tone);
        }
    }
}

struct Worker {
    emu: mpsc::Sender<EmuCommand>,
    info: Arc<Mutex<Info>>,
    controls: Arc<OutputControls>,
}

struct Playing {
    _stream: cpal::Stream,
    id: Option<String>,
    failed: Arc<AtomicBool>,
}

fn outputs(host: &cpal::Host) -> Vec<(String, String)> {
    host.output_devices()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            Some((
                d.id().ok()?.to_string(),
                d.description().ok()?.name().to_owned(),
            ))
        })
        .collect()
}

// Try a returned headset before the fallback. Do not restart a working
// fallback just because the requested device is present but still busy.
fn route<T>(
    selected: Option<&str>,
    choices: impl IntoIterator<Item = (Option<String>, T)>,
    current: Option<&Option<String>>,
    mut start: impl FnMut(T) -> bool,
) -> Status {
    for (id, device) in choices {
        if current == Some(&id) || start(device) {
            return if selected.is_some() && id.as_deref() != selected {
                Status::Fallback
            } else {
                Status::Playing
            };
        }
    }
    Status::Unavailable
}

impl Worker {
    fn run(&self, rx: mpsc::Receiver<Request>, mut selected: Option<String>) {
        let host = cpal::default_host();
        let mut active = false;
        let mut playing: Option<Playing> = None;
        let mut next = Instant::now();
        loop {
            let request = if active {
                match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                    Ok(value) => Some(value),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            } else if let Ok(value) = rx.recv() {
                Some(value)
            } else {
                break;
            };
            match request {
                Some(Request::Attach) => {
                    active = true;
                    // A load or reset replaced the APU queue.
                    playing = None;
                }
                Some(Request::Stop) => {
                    active = false;
                    playing = None;
                    let _ = self.emu.send(EmuCommand::AudioOutput(None));
                    self.info.lock().unwrap().status = Status::Idle;
                    continue;
                }
                Some(Request::Select(id)) => selected = id,
                Some(Request::Scan) => {
                    let devices = outputs(&host);
                    self.info.lock().unwrap().devices = devices;
                    if Instant::now() < next {
                        continue;
                    }
                }
                None => {}
            }
            if !active {
                continue;
            }
            if playing
                .as_ref()
                .is_some_and(|s| s.failed.load(Ordering::Relaxed))
            {
                playing = None;
            }
            let preferred = selected
                .as_deref()
                .and_then(|id| host.device_by_id(&id.parse().ok()?));
            let candidates = preferred
                .into_iter()
                .chain(std::iter::once_with(|| host.default_output_device()).flatten())
                .map(|device| (device.id().ok().map(|id| id.to_string()), device));
            let old = playing.as_ref().map(|p| p.id.clone());
            let status = route(selected.as_deref(), candidates, old.as_ref(), |device| {
                if let Some(new) = self.open(device) {
                    playing = Some(new);
                    true
                } else {
                    false
                }
            });
            if status == Status::Unavailable {
                playing = None;
                let _ = self.emu.send(EmuCommand::AudioOutput(None));
            }
            self.info.lock().unwrap().status = status;
            next = Instant::now() + RETRY;
        }
    }

    fn open(&self, device: cpal::Device) -> Option<Playing> {
        let supported = device.default_output_config().ok()?;
        let config: cpal::StreamConfig = supported.into();
        let rate = config.sample_rate;
        if config.channels == 0 || rate == 0 {
            return None;
        }
        let (send, inbox) = mpsc::sync_channel(1);
        let feed = Feed {
            inbox,
            queue: None,
            controls: self.controls.clone(),
        };
        let failed = Arc::new(AtomicBool::new(false));
        use cpal::SampleFormat::*;
        let stream = match supported.sample_format() {
            I16 => feed.stream::<i16>(&device, config, failed.clone()),
            U16 => feed.stream::<u16>(&device, config, failed.clone()),
            F32 => feed.stream::<f32>(&device, config, failed.clone()),
            I32 => feed.stream::<i32>(&device, config, failed.clone()),
            F64 => feed.stream::<f64>(&device, config, failed.clone()),
            _ => return None,
        }
        .and_then(|s| {
            s.play()?;
            Ok(s)
        })
        .map_err(|e| log::warn!("Cannot open audio output: {e}"))
        .ok()?;
        self.emu
            .send(EmuCommand::AudioOutput(Some(Device {
                rate,
                send,
                controls: self.controls.clone(),
            })))
            .ok()?;
        Some(Playing {
            _stream: stream,
            id: device.id().ok().map(|id| id.to_string()),
            failed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a working OS audio output, opens it muted"]
    fn muted_real_device_survives_an_unavailable_preference_and_restart() {
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut gb = Box::<GameBoy>::default();
            while let Ok(command) = rx.recv() {
                if let EmuCommand::AudioOutput(Some(device)) = command {
                    device.attach(&mut gb);
                }
            }
        });
        let controls = Arc::new(OutputControls::default());
        controls.set_enabled(false);
        let mut playback = Playback::new(true, tx, None, controls);
        fn expect(playback: &mut Playback, expected: Status) {
            let start = Instant::now();
            loop {
                let status = playback.settings().status;
                if status == expected {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(15),
                    "{status:?} waiting for {expected:?}"
                );
                std::thread::sleep(Duration::from_millis(40));
            }
        }
        playback.attach();
        expect(&mut playback, Status::Playing);
        playback.select(Some("missing device".to_owned()));
        expect(&mut playback, Status::Fallback);
        playback.select(None);
        expect(&mut playback, Status::Playing);
        playback.stop();
        expect(&mut playback, Status::Idle);
        playback.attach();
        expect(&mut playback, Status::Playing);
        playback.stop();
        expect(&mut playback, Status::Idle);
        drop(playback);
        worker.join().unwrap();
    }

    #[test]
    fn reconnect_busy_output_and_follow_changes_to_the_default() {
        let speaker = Some(String::from("speaker"));
        let phones = Some(String::from("phones"));
        let default = (speaker.clone(), true);
        let preferred = (phones.clone(), true);
        let mut opens = 0;
        let mut start = |ok| {
            opens += 1;
            ok
        };
        assert_eq!(
            route(Some("phones"), [default.clone()], None, &mut start),
            Status::Fallback
        );
        assert_eq!(
            route(
                Some("phones"),
                [(phones.clone(), false), default.clone()],
                Some(&speaker),
                &mut start
            ),
            Status::Fallback
        );
        assert_eq!(
            route(
                Some("phones"),
                [preferred.clone(), default.clone()],
                Some(&speaker),
                &mut start
            ),
            Status::Playing
        );
        assert_eq!(
            route(None, [preferred], Some(&phones), &mut start),
            Status::Playing
        );
        assert_eq!(
            route(None, [default], Some(&phones), &mut start),
            Status::Playing
        );
        assert_eq!(
            route(None, [], Some(&speaker), &mut start),
            Status::Unavailable
        );
        assert_eq!(opens, 4);
    }
}
