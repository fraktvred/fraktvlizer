//! Where modulation signals come from: the tempo (tapped in) and the audio
//! input's level in three bands and as a spectrum; and, in `input`, control events from MIDI
//! and OSC. Knows nothing about the engine or the UI; the UI turns the
//! signals into the engine's `Signals` each frame and applies the events.
// tests may `lock().unwrap()` (clippy.toml); the non-test build still lints the crate's own code
#![cfg_attr(test, allow(clippy::disallowed_methods))]
mod artnet;
mod dmx;
mod echo;
mod enttec;
mod input;
mod sacn;
mod sections;
mod tap;
mod usb;

mod analyzer;
mod audio;
mod levels;
mod tempo;

use analyzer::*;
use levels::*;
use tempo::*;

pub use analyzer::{Analyzer, CROSSOVERS, MAX_GAIN, MAX_WINDOW, RELEASE, RELEASE_RANGE};
pub use artnet::Node as ArtNode;
pub use audio::{SYSTEM_AUDIO, audio_inputs, has_system_audio, listen};
pub use dmx::{DeskPort, Dmx, DmxIn, DmxStatus, SharedDmxStatus};
pub use echo::{Echo, Held, echo_message};
pub use levels::{LOWEST_HZ, Levels, OCTAVES, SPECTRUM_BINS};
pub use tempo::{AutoTempo, BEATS_PER_BAR, DEFAULT_RANGE, Found, TAP_WINDOW, TEMPO_RANGES, Tempo, estimate};
pub use usb::{Usb, serial_ports};

/// A running audio input; dropping it stops the input.
pub use cpal::Stream as AudioStream;
pub use input::{Event, Osc, Source, Wake, device_name, listen_midi, listen_osc, midi_event, osc_events, watch_midi};
pub use midir::MidiInputConnection;
pub use sections::{CATCH_BEATS, KICK_ONSET, RISE, Reading, Section, Sections};
pub use tap::{TAP_CHANNELS, TAP_SECONDS, Tap};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Locks a mutex, ignoring poison, as `engine::lock` does (this crate cannot depend on the engine):
/// what the threads share are whole values, so one thread's panic must not spread to the others.
#[allow(clippy::disallowed_methods)]
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
