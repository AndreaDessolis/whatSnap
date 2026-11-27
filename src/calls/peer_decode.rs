//! Decodes the peer's standard Opus on a thread of its own, between the
//! backend's audio socket and the render thread. Decoding at 48 kHz with Deep
//! PLC, NoLACE and the bandwidth extension (twice for a stereo peer) takes
//! long enough on a slow PC that the render thread, which has to hand the
//! sound card audio every 10 ms, missed its turns when it decoded too: the
//! card then played gaps and the backlog behind them made the call lag.
//!
//! The jitter buffer is shared: this thread pushes packets and decodes what is
//! due, and the render thread only asks it to fill in when it has run dry,
//! without ever waiting for it (see Playout::next).

use std::{
	collections::VecDeque,
	sync::{Arc, Mutex},
};

use crate::calls::opus_jitter::OpusJitter;

/// The peer's jitter buffer, shared by the decode and render threads.
pub(crate) type SharedJitter = Arc<Mutex<OpusJitter>>;

/// What the backend sends the playout: audio it decoded (MLow, group mixes),
/// or one of the peer's standard Opus packets; and what the decode thread
/// passes on to the render thread.
pub(crate) enum Incoming {
	Pcm(Vec<f32>),
	Opus {
		sequence: u16,
		timestamp: u32,
		packet: Vec<u8>,
	},
	/// The call's audio rate changed (16000, 24000 or 48000).
	AudioRate(u32),
	/// Whether to encode with DTX ([4][on u8]).
	AudioDTX(bool),
	/// A new Opus stream: the render thread fills in from this jitter buffer
	/// when it runs dry.
	OpusStream(SharedJitter),
	/// Opus already decoded, at the playout rate, with its stereo side.
	Decoded {
		pcm: Vec<f32>,
		side: Vec<f32>,
	},
}

/// The decode thread's state: the current Opus stream, if any.
pub(crate) struct PeerDecoder {
	rate: u32,
	jitter: Option<SharedJitter>,
	out: VecDeque<f32>,
}

impl PeerDecoder {
	pub(crate) fn new(rate: u32) -> Self {
		Self { rate, jitter: None, out: VecDeque::new() }
	}

	/// Turns one item from the backend into what the render thread gets,
	/// handed to `send` in order. `enhanced`: Deep PLC, NoLACE and the
	/// bandwidth extension are on.
	pub(crate) fn handle(&mut self, item: Incoming, enhanced: bool, send: &mut impl FnMut(Incoming)) {
		match item {
			Incoming::Opus { sequence, timestamp, packet } => {
				if self.jitter.is_none() {
					match OpusJitter::new(self.rate) {
						Ok(jitter) => {
							crate::calls::audio::log_line(
								"playout: the peer sends standard Opus; decoding it at 48 kHz (Deep PLC, NoLACE, bandwidth extension) on the decode thread",
							);
							let shared = Arc::new(Mutex::new(jitter));
							self.jitter = Some(shared.clone());
							send(Incoming::OpusStream(shared));
						}
						Err(e) => {
							crate::calls::audio::log_line(&format!("playout: no Opus decoder: {e}"));
							return;
						}
					}
				}
				let Some(shared) = self.jitter.as_ref() else { return };
				// Held while the result is handed on, so the render thread
				// never fills in for audio that is decoded but not yet queued.
				let mut jitter = shared.lock().unwrap_or_else(|e| e.into_inner());
				jitter.set_enhanced(enhanced);
				jitter.push(sequence, timestamp, packet);
				jitter.drain_ready(&mut self.out);
				let side: Vec<f32> = jitter.side.drain(..).collect();
				if !self.out.is_empty() || !side.is_empty() {
					send(Incoming::Decoded { pcm: self.out.drain(..).collect(), side });
				}
			}
			Incoming::Pcm(frame) => {
				// Decoded audio again (MLow, or a group's mix): the Opus
				// stream, if there was one, is over.
				self.jitter = None;
				send(Incoming::Pcm(frame));
			}
			other => send(other),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::audio::libopus::{Application, Bitrate, Channels, Encoder};

	fn packets(count: usize) -> Vec<Vec<u8>> {
		let mut encoder = Encoder::new(16000, Channels::Mono, Application::Voip).unwrap();
		encoder.set_bitrate(Bitrate::Bits(24000)).unwrap();
		(0..count)
			.map(|n| {
				let pcm: Vec<f32> = (n * 960..(n + 1) * 960)
					.map(|i| 0.3 * (2.0 * std::f32::consts::PI * 210.0 * i as f32 / 16000.0).sin())
					.collect();
				let mut out = vec![0u8; 1275];
				let len = encoder.encode_float(&pcm, &mut out).unwrap();
				out.truncate(len);
				out
			})
			.collect()
	}

	#[test]
	fn opus_is_decoded_here_and_handed_on_in_order() {
		let mut decoder = PeerDecoder::new(48000);
		let mut sent = Vec::new();
		for (n, packet) in packets(3).into_iter().enumerate() {
			decoder.handle(
				Incoming::Opus { sequence: n as u16, timestamp: (n * 960) as u32, packet },
				true,
				&mut |item| sent.push(item),
			);
		}
		assert!(matches!(sent[0], Incoming::OpusStream(_)), "the stream wasn't announced first");
		let decoded: usize = sent
			.iter()
			.map(|item| match item {
				Incoming::Decoded { pcm, side } => {
					assert_eq!(pcm.len(), side.len());
					pcm.len()
				}
				_ => 0,
			})
			.sum();
		assert_eq!(decoded, 3 * 960 * 3);
	}

	#[test]
	fn decoded_audio_ends_the_opus_stream() {
		let mut decoder = PeerDecoder::new(48000);
		let mut sent = Vec::new();
		let p = packets(2);
		decoder.handle(Incoming::Opus { sequence: 0, timestamp: 0, packet: p[0].clone() }, true, &mut |i| sent.push(i));
		decoder.handle(Incoming::Pcm(vec![0.0; 960]), true, &mut |i| sent.push(i));
		decoder
			.handle(Incoming::Opus { sequence: 1, timestamp: 960, packet: p[1].clone() }, true, &mut |i| sent.push(i));
		let streams = sent.iter().filter(|i| matches!(i, Incoming::OpusStream(_))).count();
		assert_eq!(streams, 2, "a stream after PCM must start afresh");
	}
}
