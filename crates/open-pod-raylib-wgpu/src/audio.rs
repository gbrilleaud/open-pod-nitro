// SPDX-License-Identifier: GPL-3.0-or-later
//! raylib's audio stream on cpal: the caller fills blocks, two of which wait at most.
//!
//! The device's stream lives on a thread of its own, which opens another when the device goes
//! away or the system's default changes: the game's sound follows, as with raylib.
//!
//! # Safety
//! As in `ffi`.
#![allow(unsafe_code, clippy::missing_safety_doc, reason = "C's signatures")]

use std::collections::VecDeque;
use std::ffi::{c_int, c_void};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample};

/// How long to leave the system before opening a device again.
const RETRY: Duration = Duration::from_millis(500);
/// How loud raylib plays a stream panned to the centre: `x * (3 - x * x) / 2` at a half, its
/// pan law (`MixAudioFrames`).
const CENTRE: f32 = 0.6875;

/// raylib's handle; the stream itself is the module's, the game having only one.
#[derive(Clone, Copy, Debug)]
pub struct AudioStream {
    pub sampleRate: u32,
    pub sampleSize: u32,
    pub channels: u32,
}

/// What waits for the speakers.
struct Queue {
    /// Left and right, at `rate`.
    frames: VecDeque<[f32; 2]>,
    rate: f64,
    /// Between the two frames heard last, how far along the output is.
    at: f64,
    around: [[f32; 2]; 2],
    playing: bool,
}

impl Queue {
    /// The next frame at `rate`: straight between the two of the stream it falls between,
    /// silence once they run out.
    fn next(&mut self, rate: f64) -> [f32; 2] {
        if !self.playing {
            return [0.0; 2];
        }
        self.at += self.rate / rate;
        while self.at >= 1.0 {
            self.at -= 1.0;
            let next = self.frames.pop_front().unwrap_or_default();
            self.around = [self.around[1], next];
        }
        let [from, to] = self.around;
        let along = self.at as f32;
        [0, 1].map(|side| from[side] + (to[side] - from[side]) * along)
    }
}

struct Device {
    queue: Arc<Mutex<Queue>>,
    /// Dropped to end the thread.
    stop: Sender<()>,
    thread: JoinHandle<()>,
}

struct Audio {
    device: Option<Device>,
    /// Frames a block.
    block: usize,
}

static AUDIO: Mutex<Audio> = Mutex::new(Audio {
    device: None,
    block: 1024,
});

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `f` on the queue and the frames of a block; the default without a device.
fn with_queue<R: Default>(f: impl FnOnce(&mut Queue, usize) -> R) -> R {
    let audio = lock(&AUDIO);
    let block = audio.block;
    let queue = audio.device.as_ref().map(|device| device.queue.clone());
    drop(audio);
    queue.map_or_else(R::default, |queue| f(&mut lock(&queue), block))
}

/// Opens the default device on this thread; what goes wrong with it later goes to `failed`.
fn open(queue: &Arc<Mutex<Queue>>, failed: Sender<()>) -> Result<cpal::Stream, cpal::Error> {
    let host = cpal::default_host();
    let device = (host.default_output_device())
        .ok_or_else(|| cpal::Error::from(ErrorKind::DeviceNotAvailable))?;
    let config = device.default_output_config()?;
    log::info!("audio: {device}, {config:?}");
    let stream = match config.sample_format() {
        SampleFormat::F32 => stream::<f32>(&device, config.into(), queue, failed),
        SampleFormat::I16 => stream::<i16>(&device, config.into(), queue, failed),
        SampleFormat::I24 => stream::<cpal::I24>(&device, config.into(), queue, failed),
        SampleFormat::I32 => stream::<i32>(&device, config.into(), queue, failed),
        SampleFormat::U8 => stream::<u8>(&device, config.into(), queue, failed),
        SampleFormat::U16 => stream::<u16>(&device, config.into(), queue, failed),
        SampleFormat::F64 => stream::<f64>(&device, config.into(), queue, failed),
        _ => Err(ErrorKind::UnsupportedConfig.into()),
    }?;
    stream.play()?;
    Ok(stream)
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    queue: &Arc<Mutex<Queue>>,
    failed: Sender<()>,
) -> Result<cpal::Stream, cpal::Error> {
    let queue = queue.clone();
    let rate = f64::from(config.sample_rate);
    let channels = usize::from(config.channels.max(1));
    device.build_output_stream(
        config,
        move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
            let mut queue = lock(&queue);
            for frame in out.chunks_mut(channels) {
                write_frame(frame, queue.next(rate).map(|side| side * CENTRE));
            }
        },
        move |error| match error.kind() {
            ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => {
                log::debug!("audio: {error}");
            }
            _ => {
                log::warn!("audio: {error}");
                let _ = failed.send(());
            }
        },
        None,
    )
}

/// Left and right to the first two speakers, both to a single one, none to the others.
fn write_frame<T: SizedSample + FromSample<f32>>(frame: &mut [T], [left, right]: [f32; 2]) {
    if let [only] = frame {
        *only = T::from_sample(f32::midpoint(left, right).clamp(-1.0, 1.0));
        return;
    }
    for (k, sample) in frame.iter_mut().enumerate() {
        let value = match k {
            0 => left,
            1 => right,
            _ => 0.0,
        };
        *sample = T::from_sample(value.clamp(-1.0, 1.0));
    }
}

/// Keeps a stream open until `stop` closes.
fn keep_open(queue: &Arc<Mutex<Queue>>, stop: &Receiver<()>, opened: &Sender<bool>) {
    let (failed, failures) = channel();
    let mut stream = match open(queue, failed.clone()) {
        Ok(stream) => Some(stream),
        Err(error) => {
            log::warn!("no audio device: {error}");
            let _ = opened.send(false);
            return;
        }
    };
    let _ = opened.send(true);
    loop {
        match stop.recv_timeout(RETRY) {
            Err(RecvTimeoutError::Timeout) => {}
            _ => return,
        }
        if failures.try_iter().count() > 0 {
            stream = None;
        }
        if stream.is_none() {
            stream = open(queue, failed.clone())
                .inspect_err(|error| log::debug!("no audio device yet: {error}"))
                .ok();
        }
        if stream.is_none() {
            // As if it played: the game's sounds go by instead of waiting for a device.
            let mut queue = lock(queue);
            let gone = (queue.rate * RETRY.as_secs_f64()) as usize;
            let gone = gone.min(queue.frames.len());
            queue.frames.drain(..gone);
        }
    }
}

/// Opens the default device.
pub unsafe fn InitAudioDevice() {
    let queue = Arc::new(Mutex::new(Queue {
        frames: VecDeque::new(),
        rate: 44_100.0,
        at: 0.0,
        around: [[0.0; 2]; 2],
        playing: false,
    }));
    let (stop, stopped) = channel();
    let (opened, is_open) = channel();
    let thread = {
        let queue = queue.clone();
        std::thread::spawn(move || keep_open(&queue, &stopped, &opened))
    };
    if is_open.recv() == Ok(true) {
        lock(&AUDIO).device = Some(Device {
            queue,
            stop,
            thread,
        });
    } else {
        let _ = thread.join();
    }
}

pub unsafe fn IsAudioDeviceReady() -> bool {
    lock(&AUDIO).device.is_some()
}

pub unsafe fn CloseAudioDevice() {
    let device = lock(&AUDIO).device.take();
    if let Some(Device { stop, thread, .. }) = device {
        drop(stop);
        let _ = thread.join();
    }
}

/// The frames of a block.
pub unsafe fn SetAudioStreamBufferSizeDefault(frames: c_int) {
    lock(&AUDIO).block = frames.max(1) as usize;
}

/// A stream; only 32-bit float in stereo is played.
pub unsafe fn LoadAudioStream(rate: u32, sample_bits: u32, channels: u32) -> AudioStream {
    if (sample_bits, channels) != (32, 2) {
        log::error!("audio stream of {sample_bits} bits, {channels} channels not supported");
    }
    with_queue(|queue, _| queue.rate = f64::from(rate));
    AudioStream {
        sampleRate: rate,
        sampleSize: sample_bits,
        channels,
    }
}

pub unsafe fn PlayAudioStream(_: AudioStream) {
    with_queue(|queue, _| queue.playing = true);
}

/// Whether there is room for a block.
pub unsafe fn IsAudioStreamProcessed(_: AudioStream) -> bool {
    with_queue(|queue, block| queue.frames.len() <= block)
}

/// Queues a block.
///
/// # Safety
/// `data` holds `frames` frames of the stream: two floats each.
pub unsafe fn UpdateAudioStream(_: AudioStream, data: *const c_void, frames: c_int) {
    // SAFETY: the caller's word.
    let frames =
        unsafe { std::slice::from_raw_parts(data.cast::<[f32; 2]>(), frames.max(0) as usize) };
    with_queue(|queue, _| queue.frames.extend(frames));
}

pub unsafe fn UnloadAudioStream(_: AudioStream) {
    with_queue(|queue, _| {
        queue.playing = false;
        queue.frames.clear();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(frames: &[[f32; 2]], rate: f64) -> Queue {
        Queue {
            frames: frames.iter().copied().collect(),
            rate,
            at: 0.0,
            around: [[0.0; 2]; 2],
            playing: true,
        }
    }

    /// At the stream's own rate its frames come out as they went in, then silence.
    #[test]
    fn frames_go_through() {
        let mut queue = queue(&[[0.5, -0.5], [0.25, 0.0]], 44_100.0);
        let heard: Vec<_> = (0..5).map(|_| queue.next(44_100.0)).collect();
        assert_eq!(
            heard,
            [[0.0; 2], [0.5, -0.5], [0.25, 0.0], [0.0; 2], [0.0; 2]]
        );
    }

    /// Twice the rate hears a frame between each two.
    #[test]
    fn a_faster_device_hears_between_frames() {
        let mut queue = queue(&[[1.0, 0.0], [0.0, 1.0]], 22_050.0);
        let heard: Vec<_> = (0..6).map(|_| queue.next(44_100.0)).collect();
        assert_eq!(heard[3], [1.0, 0.0]);
        assert_eq!(heard[4], [0.5, 0.5]);
    }

    /// Two speakers take a side each, one takes both, more stay silent.
    #[test]
    fn sides_go_to_their_speakers() {
        let mut two = [0.0_f32; 4];
        write_frame(&mut two, [0.5, 1.5]);
        assert_eq!(two, [0.5, 1.0, 0.0, 0.0]);
        let mut one = [0.0_f32];
        write_frame(&mut one, [0.5, 0.0]);
        assert_eq!(one, [0.25]);
    }
}
