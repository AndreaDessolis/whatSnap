use std::{
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
		mpsc,
	},
	thread::JoinHandle,
	time::Duration,
};

use windows::Win32::{
	Foundation::WAIT_OBJECT_0,
	Media::Audio::{AUDCLNT_BUFFERFLAGS_SILENT, IAudioCaptureClient, eCapture},
	System::{
		Com::{COINIT_MULTITHREADED, CoInitializeEx},
		Threading::WaitForSingleObject,
	},
};

use crate::{
	audio::{
		voice_dsp::VoiceCleanup,
		wav::{WavSpec, WavWriter},
	},
	calls::audio::{ComGuard, EventGuard, log_line, open_communications_stream},
};

const OUTPUT_SAMPLE_RATE: u32 = 48000;

pub struct RecordingSession {
	stop: Arc<AtomicBool>,
	thread: Option<JoinHandle<()>>,
}

impl RecordingSession {
	pub fn start(path: &str, preferred_device_name: Option<String>, clean_up: bool) -> crate::error::Result<Self> {
		let stop = Arc::new(AtomicBool::new(false));
		let stop_thread = Arc::clone(&stop);
		let path = path.to_string();
		let (ready_tx, ready_rx) = mpsc::channel::<crate::error::Result<()>>();

		let thread = crate::util::spawn_named("voice recorder", move || {
			run_recording_session(&stop_thread, &path, preferred_device_name.as_deref(), clean_up, ready_tx);
		});

		match ready_rx.recv_timeout(Duration::from_secs(3)) {
			Ok(Ok(())) => Ok(Self { stop, thread: Some(thread) }),
			Ok(Err(e)) => {
				let _ = thread.join();
				Err(e)
			}
			Err(_) => {
				stop.store(true, Ordering::Relaxed);
				let _ = thread.join();
				Err(crate::error::err!("timed out opening the recording device"))
			}
		}
	}

	/// Like `start`, but opens the device on a background thread instead of
	/// blocking the caller - `start`'s brief block is fine on a worker
	/// thread but freezes the whole UI when called from the wx event
	/// handler. `on_ready` runs on that background thread once the device
	/// has been confirmed open (or failed), so it must hand the result off
	/// rather than touch UI state directly.
	pub fn start_async(
		path: &str,
		preferred_device_name: Option<String>,
		clean_up: bool,
		on_ready: impl FnOnce(crate::error::Result<Self>) + Send + 'static,
	) {
		let path = path.to_string();
		crate::util::spawn_named("voice recorder stop", move || {
			let result = Self::start(&path, preferred_device_name, clean_up);
			on_ready(result);
		});
	}

	pub fn finish(mut self) {
		self.stop.store(true, Ordering::Relaxed);
		if let Some(t) = self.thread.take() {
			let _ = t.join();
		}
	}
}

impl Drop for RecordingSession {
	fn drop(&mut self) {
		// Safety net for a session that's dropped without an explicit
		// `finish()` call (e.g. an early-return error path elsewhere) - still
		// signal the capture thread to stop and flush rather than leaking it.
		self.stop.store(true, Ordering::Relaxed);
	}
}

/// The loudest sample since the composer last drew the recording waveform,
/// as f32 bits (non-negative floats order the same as their bits).
static LEVEL: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn note_level(frames: &[[f32; 2]]) {
	let peak = frames.iter().fold(0.0f32, |m, [l, r]| m.max(l.abs()).max(r.abs())).min(1.0);
	LEVEL.fetch_max(peak.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// The loudest sample since the last call, 0.0 to 1.0.
pub fn take_level() -> f32 {
	f32::from_bits(LEVEL.swap(0, std::sync::atomic::Ordering::Relaxed))
}

fn run_recording_session(
	stop: &AtomicBool,
	path: &str,
	preferred_device_name: Option<&str>,
	clean_up: bool,
	ready_tx: mpsc::Sender<crate::error::Result<()>>,
) {
	if let Err(e) = run_recording_session_inner(stop, path, preferred_device_name, clean_up, ready_tx) {
		log_line(&format!("voice recording session ended with error: {:?}", e));
	}
}

fn run_recording_session_inner(
	stop: &AtomicBool,
	path: &str,
	preferred_device_name: Option<&str>,
	clean_up: bool,
	ready_tx: mpsc::Sender<crate::error::Result<()>>,
) -> crate::error::Result<()> {
	unsafe {
		CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
		let _com_guard = ComGuard;

		let wasapi = match open_communications_stream(eCapture, "voice-recording", preferred_device_name, false, false)
		{
			Ok(w) => w,
			Err(e) => {
				let _ = ready_tx.send(Err(e));
				return Ok(());
			}
		};
		let _event_guard = EventGuard(wasapi.event);
		let capture_client: IAudioCaptureClient = wasapi.client.GetService()?;

		let spec = WavSpec { channels: 2, sample_rate: OUTPUT_SAMPLE_RATE };
		let mut writer = match WavWriter::create(path, spec) {
			Ok(w) => w,
			Err(e) => {
				let _ = ready_tx.send(Err(crate::error::err!("failed to create wav file: {}", e)));
				return Ok(());
			}
		};

		let mut resampler = StereoResampler::new(wasapi.sample_rate, wasapi.channels);
		let mut cleanup = clean_up.then(VoiceCleanup::new);
		let mut scratch: Vec<f32> = Vec::new();
		let write = |writer: &mut WavWriter, frames: &[[f32; 2]]| {
			for [left, right] in frames {
				let _ = writer.write_sample((left.clamp(-1.0, 1.0) * 32767.0) as i16);
				let _ = writer.write_sample((right.clamp(-1.0, 1.0) * 32767.0) as i16);
			}
		};

		wasapi.client.Start()?;
		let _ = ready_tx.send(Ok(()));
		log_line("voice recording stream started");

		while !stop.load(Ordering::Relaxed) {
			if WaitForSingleObject(wasapi.event, 200) != WAIT_OBJECT_0 {
				continue;
			}
			loop {
				let packet_len = capture_client.GetNextPacketSize()?;
				if packet_len == 0 {
					break;
				}
				let mut data_ptr: *mut u8 = std::ptr::null_mut();
				let mut num_frames: u32 = 0;
				let mut flags: u32 = 0;
				capture_client.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)?;

				let silent = data_ptr.is_null() || (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
				let total_samples = num_frames as usize * wasapi.channels as usize;
				scratch.clear();
				if silent {
					scratch.resize(total_samples, 0.0);
				} else if wasapi.is_float {
					scratch.extend_from_slice(std::slice::from_raw_parts(data_ptr as *const f32, total_samples));
				} else if wasapi.bits_per_sample == 16 {
					let src = std::slice::from_raw_parts(data_ptr as *const i16, total_samples);
					scratch.extend(src.iter().map(|&s| s as f32 / 32768.0));
				} else {
					scratch.resize(total_samples, 0.0);
				}

				capture_client.ReleaseBuffer(num_frames)?;

				let frames = resampler.process(&scratch);
				note_level(&frames);
				match cleanup.as_mut() {
					Some(c) => write(&mut writer, &c.process(&frames)),
					None => write(&mut writer, &frames),
				}
			}
		}

		wasapi.client.Stop()?;
		if let Some(c) = cleanup.as_mut() {
			write(&mut writer, &c.finish());
		}
		let _ = writer.finalize();
		log_line("voice recording session exiting (stop set)");
	}
	Ok(())
}

struct StereoResampler {
	channels: u16,
	apply_lowpass: bool,
	lp1: [f32; 2],
	lp2: [f32; 2],
	lp_alpha: f32,
	accum: [Vec<f32>; 2],
	resample_phase: f64,
	step: f64,
}

impl StereoResampler {
	fn new(sample_rate: u32, channels: u16) -> Self {
		let apply_lowpass = sample_rate > OUTPUT_SAMPLE_RATE;
		let lp_target_hz: f32 = (OUTPUT_SAMPLE_RATE as f32 / 2.0) * 0.9;
		let lp_cutoff_hz = lp_target_hz / (2.0_f32.sqrt() - 1.0).sqrt();
		let lp_rc = 1.0 / (2.0 * std::f32::consts::PI * lp_cutoff_hz);
		let lp_dt = 1.0 / sample_rate as f32;
		let lp_alpha = lp_dt / (lp_rc + lp_dt);
		Self {
			channels: channels.max(1),
			apply_lowpass,
			lp1: [0.0; 2],
			lp2: [0.0; 2],
			lp_alpha,
			accum: [Vec::new(), Vec::new()],
			resample_phase: 0.0,
			step: sample_rate as f64 / OUTPUT_SAMPLE_RATE as f64,
		}
	}

	fn process(&mut self, data: &[f32]) -> Vec<[f32; 2]> {
		for frame in data.chunks(self.channels as usize) {
			let raw = [frame[0], if frame.len() > 1 { frame[1] } else { frame[0] }];
			for c in 0..2 {
				let filtered = if self.apply_lowpass {
					self.lp1[c] += self.lp_alpha * (raw[c] - self.lp1[c]);
					self.lp2[c] += self.lp_alpha * (self.lp1[c] - self.lp2[c]);
					self.lp2[c]
				} else {
					raw[c]
				};
				self.accum[c].push(filtered);
			}
		}

		let mut out = Vec::new();
		while self.resample_phase.floor() as usize + 1 < self.accum[0].len() {
			let idx = self.resample_phase.floor() as usize;
			let frac = (self.resample_phase - idx as f64) as f32;
			let mut sample = [0.0f32; 2];
			for c in 0..2 {
				sample[c] = self.accum[c][idx] + (self.accum[c][idx + 1] - self.accum[c][idx]) * frac;
			}
			out.push(sample);
			self.resample_phase += self.step;
		}
		let consumed = (self.resample_phase.floor() as usize).min(self.accum[0].len());
		if consumed > 0 {
			self.accum[0].drain(0..consumed);
			self.accum[1].drain(0..consumed);
			self.resample_phase -= consumed as f64;
		}
		out
	}
}
