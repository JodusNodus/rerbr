//! The audio device: the system's default output through cpal, fed by a [`Render`]er (the drive's [`Mixer`], the
//! menus' `MenuMixer`) at the device's rate. The stereo
//! mix goes to the first two channels and their average to any others; a mono device takes the average.

use std::sync::{mpsc, Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::mixer::Mixer;

/// What the output plays: stereo frames, -1 to 1, into `out` (overwritten).
pub trait Render: Send + 'static {
    fn render(&mut self, out: &mut [[f32; 2]]);
}

impl Render for Mixer {
    fn render(&mut self, out: &mut [[f32; 2]]) {
        Mixer::render(self, out);
    }
}

/// A playing output stream, held by its own thread: a cpal stream stays on the thread that made it, and the output can
/// then be made on one thread (the viewer's loading) and played from another. Dropping it stops the sound.
pub struct Output {
    /// Pauses (`true`) or restarts the stream; dropped, the thread drops the stream.
    paused: mpsc::Sender<bool>,
}

impl Output {
    /// Opens the default output and plays the mixer `make` builds for its rate.
    pub fn start<M: Render>(make: impl FnOnce(u32) -> M) -> Result<(Output, Arc<Mutex<M>>), String> {
        let device = cpal::default_host().default_output_device().ok_or("no audio output device")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let mixer = Arc::new(Mutex::new(make(supported.sample_rate())));
        let shared = mixer.clone();
        let (paused, pauses) = mpsc::channel();
        let (started, start) = mpsc::channel();
        let play = move || match open(&device, supported, &shared) {
            Ok(stream) => {
                let _ = started.send(Ok(()));
                for paused in pauses {
                    let result = match paused {
                        true => stream.pause(),
                        false => stream.play(),
                    };
                    if let Err(e) = result {
                        eprintln!("audio: {e}");
                    }
                }
            }
            Err(e) => {
                let _ = started.send(Err(e.to_string()));
            }
        };
        std::thread::Builder::new().name("audio".into()).spawn(play).map_err(|e| e.to_string())?;
        start.recv().map_err(|_| "the audio thread stopped".to_owned())??;
        Ok((Output { paused }, mixer))
    }

    /// Stops or restarts the stream: the renderer is not called while paused, so it goes on where it stopped.
    pub fn set_paused(&self, paused: bool) {
        let _ = self.paused.send(paused);
    }
}

/// A playing stream of `mixer` on `device`, in [`block`]s, or the device's own where it has no such ones.
fn open<M: Render>(
    device: &cpal::Device,
    supported: cpal::SupportedStreamConfig,
    mixer: &Arc<Mutex<M>>,
) -> Result<cpal::Stream, cpal::Error> {
    let build = match supported.sample_format() {
        cpal::SampleFormat::F32 => stream::<f32, M>,
        cpal::SampleFormat::I32 => stream::<i32, M>,
        cpal::SampleFormat::I24 => stream::<cpal::I24, M>,
        cpal::SampleFormat::I16 => stream::<i16, M>,
        other => {
            let message = format!("audio output format {other} is not supported");
            return Err(cpal::Error::with_message(cpal::ErrorKind::UnsupportedConfig, message));
        }
    };
    let with = |buffer_size| build(device, cpal::StreamConfig { buffer_size, ..supported.into() }, mixer);
    let short = block().and_then(|frames| with(cpal::BufferSize::Fixed(frames)).ok());
    let stream = short.map_or_else(|| with(cpal::BufferSize::Default), Ok)?;
    stream.play()?;
    eprintln!("audio: {} Hz, {} frames a block", supported.sample_rate(), stream.buffer_size().unwrap_or(0));
    Ok(stream)
}

fn stream<S: cpal::SizedSample + cpal::FromSample<f32>, M: Render>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mixer: &Arc<Mutex<M>>,
) -> Result<cpal::Stream, cpal::Error> {
    let (channels, mixer) = (usize::from(config.channels.max(1)), mixer.clone());
    let mut first = true;
    // The stereo mix, its buffer kept from block to block.
    let mut stereo = Vec::new();
    let fill = move |data: &mut [S], _: &cpal::OutputCallbackInfo| {
        if std::mem::take(&mut first) {
            realtime();
        }
        stereo.resize(data.len() / channels, [0.0; 2]);
        match mixer.lock() {
            Ok(mut mixer) => mixer.render(&mut stereo),
            Err(_) => stereo.fill([0.0; 2]),
        }
        for (frame, &[l, r]) in data.chunks_mut(channels).zip(&stereo) {
            let both = S::from_sample((l + r) * 0.5);
            match frame {
                [only] => *only = both,
                [left, right, rest @ ..] => {
                    (*left, *right) = (S::from_sample(l), S::from_sample(r));
                    rest.fill(both);
                }
                [] => {}
            }
        }
    };
    let mut dropouts = 0u32;
    let error = move |e: cpal::Error| match e.kind() {
        // The stream goes on by itself. Told at the 1st, 2nd, 4th, 8th..., not at each.
        cpal::ErrorKind::Xrun => {
            dropouts += 1;
            if dropouts.is_power_of_two() {
                eprintln!("audio: dropouts so far: {dropouts}");
            }
        }
        _ => eprintln!("audio: {e}"),
    };
    device.build_output_stream(config, fill, error, None)
}

/// The realtime priority of the callback's thread: under the sound server's own (PipeWire's 83 to 88).
#[cfg(target_os = "linux")]
const PRIORITY: libc::c_int = 10;

/// The frames a block to ask for, `None` the device's own: two are queued, so a sound comes out three to four blocks
/// after its command (`notes/sound.md` "Output"). Longer where the callback cannot be [`realtime`]: a busy machine keeps
/// it waiting then.
#[cfg(target_os = "linux")]
fn block() -> Option<u32> {
    let mut most = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: writes the limit into `most`.
    let known = unsafe { libc::getrlimit(libc::RLIMIT_RTPRIO, &mut most) } == 0;
    Some(if known && most.rlim_cur >= PRIORITY as libc::rlim_t { 512 } else { 1024 })
}

#[cfg(not(target_os = "linux"))]
fn block() -> Option<u32> {
    None
}

/// Makes the calling thread a realtime one where the system lets it, so no other program's work delays it. The
/// callback's asks for itself: PipeWire's ALSA plugin sets the thread that opens the stream back.
fn realtime() {
    #[cfg(target_os = "linux")]
    // SAFETY: sets the calling thread's own policy from a valid parameter.
    unsafe {
        libc::sched_setscheduler(0, libc::SCHED_RR, &libc::sched_param { sched_priority: PRIORITY })
    };
}
