//! Runs the sound devices. Survives a missing or unplugged one.

use std::{
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use cpal::{
    BufferSize, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::{
    RATE,
    capture::{Capture, Talk},
    mixer::Mixer,
    rate::RateConverter,
};

/// Identifies a speaker: their device key.
pub type Who = [u8; 32];

const RETRY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub inputs: Vec<DeviceInfo>,
    pub outputs: Vec<DeviceInfo>,
}

/// Lists the sound devices. Takes a moment, so not for every frame.
pub fn devices() -> Devices {
    let host = cpal::default_host();
    let list = |found: Vec<cpal::Device>| {
        let info = |d: cpal::Device| {
            Some(DeviceInfo {
                id: d.id().ok()?.to_string(),
                name: d.description().ok()?.name().to_string(),
            })
        };
        found.into_iter().filter_map(info).collect()
    };
    Devices {
        inputs: list(host.input_devices().map_or(vec![], Iterator::collect)),
        outputs: list(host.output_devices().map_or(vec![], Iterator::collect)),
    }
}

/// Which devices to use. `None` follows the Windows default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub input: Option<String>,
    pub output: Option<String>,
}

enum Cmd {
    Samples(Vec<f32>),
    Choose(Choice),
    Denoise(bool),
    InputLost,
    OutputLost,
    Stop,
}

struct Shared {
    mixer: Mutex<Mixer<Who>>,
    talk: Mutex<Talk>,
    deafened: AtomicBool,
    level: AtomicU32,
    input_ok: AtomicBool,
    output_ok: AtomicBool,
}

impl Shared {
    fn mixer(&self) -> MutexGuard<'_, Mixer<Who>> {
        self.mixer.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Engine {
    cmd: Sender<Cmd>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// `on_packet` receives each finished microphone packet.
    pub fn start(choice: Choice, on_packet: impl FnMut(Vec<u8>) + Send + 'static) -> Self {
        let (cmd, inbox) = mpsc::channel();
        let shared = Arc::new(Shared {
            mixer: Mutex::new(Mixer::new()),
            talk: Mutex::new(Talk::Muted),
            deafened: AtomicBool::new(false),
            level: AtomicU32::new(0),
            input_ok: AtomicBool::new(true),
            output_ok: AtomicBool::new(true),
        });
        let worker = Worker {
            shared: shared.clone(),
            cmd: cmd.clone(),
            choice,
            capture: None,
            denoise: true,
            input: None,
            output: None,
        };
        let thread = std::thread::Builder::new()
            .name("audio".into())
            .spawn(move || worker.run(&inbox, on_packet))
            .ok();
        Self {
            cmd,
            shared,
            thread,
        }
    }

    pub fn set_talk(&self, talk: Talk) {
        *self
            .shared
            .talk
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = talk;
    }

    pub fn set_deafened(&self, on: bool) {
        self.shared.deafened.store(on, Relaxed);
    }

    pub fn set_denoise(&self, on: bool) {
        let _ = self.cmd.send(Cmd::Denoise(on));
    }

    pub fn choose(&self, choice: Choice) {
        let _ = self.cmd.send(Cmd::Choose(choice));
    }

    pub fn push(&self, who: Who, seq: u32, opus: Vec<u8>) {
        self.shared.mixer().push(who, seq, opus);
    }

    pub fn clear(&self) {
        self.shared.mixer().clear();
    }

    pub fn set_volume(&self, who: Who, volume: f32) {
        self.shared.mixer().set_volume(who, volume);
    }

    pub fn levels(&self) -> Vec<(Who, f32)> {
        self.shared.mixer().levels()
    }

    /// How loud our own microphone is, 0 to 1.
    pub fn my_level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Relaxed))
    }

    /// Whether the microphone and the speakers work.
    pub fn working(&self) -> (bool, bool) {
        (
            self.shared.input_ok.load(Relaxed),
            self.shared.output_ok.load(Relaxed),
        )
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.cmd.send(Cmd::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Lives on its own thread together with the streams.
struct Worker {
    shared: Arc<Shared>,
    cmd: Sender<Cmd>,
    choice: Choice,
    capture: Option<Capture>,
    denoise: bool,
    input: Option<Stream>,
    output: Option<Stream>,
}

impl Worker {
    fn run(mut self, inbox: &Receiver<Cmd>, mut on_packet: impl FnMut(Vec<u8>)) {
        self.open_missing();
        let mut tried = Instant::now();
        loop {
            match inbox.recv_timeout(RETRY) {
                Ok(Cmd::Samples(pcm)) => {
                    let talk = *self
                        .shared
                        .talk
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if let Some(c) = &mut self.capture {
                        c.push(&pcm, talk).into_iter().for_each(&mut on_packet);
                        self.shared.level.store(c.level().to_bits(), Relaxed);
                    }
                }
                Ok(Cmd::Choose(choice)) => {
                    if choice.input != self.choice.input {
                        self.input = None;
                    }
                    if choice.output != self.choice.output {
                        self.output = None;
                    }
                    self.choice = choice;
                    self.open_missing();
                }
                Ok(Cmd::Denoise(on)) => {
                    self.denoise = on;
                    if let Some(c) = &mut self.capture {
                        c.set_denoise(on);
                    }
                }
                Ok(Cmd::InputLost) => self.input = None,
                Ok(Cmd::OutputLost) => self.output = None,
                Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if tried.elapsed() >= RETRY && (self.input.is_none() || self.output.is_none()) {
                self.open_missing();
                tried = Instant::now();
            }
        }
    }

    fn open_missing(&mut self) {
        let host = cpal::default_host();
        if self.input.is_none() {
            let device = pick(&host, self.choice.input.as_deref(), true);
            self.input = device.and_then(|d| self.open_input(&d));
            self.shared.input_ok.store(self.input.is_some(), Relaxed);
            if self.input.is_none() {
                self.shared.level.store(0, Relaxed);
            }
        }
        if self.output.is_none() {
            let device = pick(&host, self.choice.output.as_deref(), false);
            self.output = device.and_then(|d| self.open_output(&d));
            self.shared.output_ok.store(self.output.is_some(), Relaxed);
        }
    }

    fn open_input(&mut self, device: &cpal::Device) -> Option<Stream> {
        let found = device.default_input_config().ok()?;
        let config = StreamConfig {
            channels: found.channels(),
            sample_rate: found.sample_rate(),
            buffer_size: BufferSize::Default,
        };
        let stream = match found.sample_format() {
            SampleFormat::F32 => self.input_stream::<f32>(device, config),
            SampleFormat::I16 => self.input_stream::<i16>(device, config),
            SampleFormat::I32 => self.input_stream::<i32>(device, config),
            SampleFormat::U8 => self.input_stream::<u8>(device, config),
            _ => None,
        }?;
        stream.play().ok()?;
        let mut capture = Capture::new(config.sample_rate as usize);
        capture.set_denoise(self.denoise);
        self.capture = Some(capture);
        Some(stream)
    }

    fn input_stream<T>(&self, device: &cpal::Device, config: StreamConfig) -> Option<Stream>
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let channels = usize::from(config.channels.max(1));
        let (samples, lost) = (self.cmd.clone(), self.cmd.clone());
        let on_data = move |data: &[T], _: &cpal::InputCallbackInfo| {
            let mono = data.chunks_exact(channels).map(|f| {
                let sum: f32 = f.iter().map(|s| f32::from_sample_(*s)).sum();
                sum / channels as f32
            });
            let _ = samples.send(Cmd::Samples(mono.collect()));
        };
        let on_error = move |e: cpal::Error| {
            if is_fatal(&e) {
                let _ = lost.send(Cmd::InputLost);
            }
        };
        device
            .build_input_stream(config, on_data, on_error, None)
            .ok()
    }

    fn open_output(&self, device: &cpal::Device) -> Option<Stream> {
        let found = device.default_output_config().ok()?;
        let config = StreamConfig {
            channels: found.channels(),
            sample_rate: found.sample_rate(),
            buffer_size: BufferSize::Default,
        };
        let stream = match found.sample_format() {
            SampleFormat::F32 => self.output_stream::<f32>(device, config),
            SampleFormat::I16 => self.output_stream::<i16>(device, config),
            SampleFormat::I32 => self.output_stream::<i32>(device, config),
            SampleFormat::U8 => self.output_stream::<u8>(device, config),
            _ => None,
        }?;
        stream.play().ok()?;
        Some(stream)
    }

    fn output_stream<T>(&self, device: &cpal::Device, config: StreamConfig) -> Option<Stream>
    where
        T: SizedSample + FromSample<f32>,
    {
        let channels = usize::from(config.channels.max(1));
        let (shared, lost) = (self.shared.clone(), self.cmd.clone());
        let mut rate = RateConverter::new(RATE, config.sample_rate as usize);
        let mut ready: Vec<f32> = vec![];
        let on_data = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            let frames = data.len() / channels;
            while ready.len() < frames {
                let next = shared.mixer().mix();
                rate.push(&next, &mut ready);
            }
            // Keep mixing while deafened, so nothing old plays afterwards.
            let volume = if shared.deafened.load(Relaxed) {
                0.0
            } else {
                1.0
            };
            for (frame, s) in data.chunks_mut(channels).zip(ready.drain(..frames)) {
                frame.fill(T::from_sample_(s * volume));
            }
        };
        let on_error = move |e: cpal::Error| {
            if is_fatal(&e) {
                let _ = lost.send(Cmd::OutputLost);
            }
        };
        device
            .build_output_stream(config, on_data, on_error, None)
            .ok()
    }
}

/// The chosen device, or the default one while it is unplugged.
fn pick(host: &cpal::Host, id: Option<&str>, input: bool) -> Option<cpal::Device> {
    let chosen = id
        .and_then(|id| id.parse().ok())
        .and_then(|id| host.device_by_id(&id));
    chosen.or_else(|| {
        if input {
            host.default_input_device()
        } else {
            host.default_output_device()
        }
    })
}

/// Glitches recover by themselves; these mean the stream is gone.
fn is_fatal(e: &cpal::Error) -> bool {
    use cpal::ErrorKind::{DeviceChanged, DeviceNotAvailable, StreamInvalidated};
    matches!(
        e.kind(),
        DeviceChanged | DeviceNotAvailable | StreamInvalidated
    )
}
