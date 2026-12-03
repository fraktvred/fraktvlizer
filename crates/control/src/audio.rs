//! Audio inputs: which there are, and listening to one (`listen`).

use super::*;

/// The input that hears what the computer itself plays: a loopback of the default output device.
/// cpal records an output device when an input stream is built on it (WASAPI loopback on Windows,
/// a Core Audio process tap on macOS 14.6+, the default sink's monitor under PipeWire on Linux).
/// Linux's ALSA host, used when no PipeWire server runs, has no such thing.
pub const SYSTEM_AUDIO: &str = "System audio";

/// Whether `host` can offer [`SYSTEM_AUDIO`].
pub fn has_system_audio(host: &cpal::Host) -> bool {
    #[cfg(target_os = "linux")]
    return host.id() == cpal::HostId::PipeWire;
    #[cfg(not(target_os = "linux"))]
    {
        let _ = host;
        cfg!(any(windows, target_os = "macos"))
    }
}

/// The names of the audio inputs the system has, [`SYSTEM_AUDIO`] first where the platform can record it.
pub fn audio_inputs() -> Vec<String> {
    let host = cpal::default_host();
    let devices: Vec<String> = host
        .input_devices()
        .map(|devices| devices.filter_map(|device| Some(device.description().ok()?.name().to_string())).collect())
        .unwrap_or_default();
    has_system_audio(&host).then(|| SYSTEM_AUDIO.to_string()).into_iter().chain(devices).collect()
}

/// Start measuring the audio input named `name` (the default input when None) into `levels`.
/// Keep the returned stream alive; dropping it stops the input. It must stay on the thread that made it.
pub fn listen(levels: Levels, name: Option<&str>) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let (device, config) = match name {
        Some(SYSTEM_AUDIO) if has_system_audio(&host) => {
            let device = host.default_output_device().ok_or("no audio output to listen to")?;
            // the stream takes the output's own format; the device has no input format of its own
            let config = device.default_output_config().map_err(|e| e.to_string())?;
            (device, config)
        }
        Some(name) => {
            let device = host
                .input_devices()
                .map_err(|e| e.to_string())?
                .find(|device| device.description().is_ok_and(|d| d.name() == name))
                .ok_or_else(|| format!("no audio input named {name}"))?;
            let config = device.default_input_config().map_err(|e| e.to_string())?;
            (device, config)
        }
        None => {
            let device = host.default_input_device().ok_or("no audio input device")?;
            let config = device.default_input_config().map_err(|e| e.to_string())?;
            (device, config)
        }
    };
    let format = config.sample_format();
    let stream = match format {
        cpal::SampleFormat::F32 => input_stream::<f32>(&device, config, levels),
        // most interfaces give floats in shared mode; some drivers give integers
        cpal::SampleFormat::I16 => input_stream::<i16>(&device, config, levels),
        cpal::SampleFormat::I32 => input_stream::<i32>(&device, config, levels),
        cpal::SampleFormat::U16 => input_stream::<u16>(&device, config, levels),
        other => return Err(format!("audio input delivers {other:?} samples, which the app cannot read")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

/// The input stream of `device` in its own sample type `T`, measured as floats.
fn input_stream<T>(device: &cpal::Device, config: cpal::SupportedStreamConfig, levels: Levels) -> Result<cpal::Stream, String>
where
    T: cpal::SizedSample,
    f32: cpal::FromSample<T>,
{
    let channels = config.channels() as usize;
    let problem = levels.problem.clone();
    // made here, never in the callback: it is the ring's one allocation
    let tap = Arc::new(Tap::new(config.sample_rate()));
    *lock(&levels.tap) = Some(tap.clone());
    let mut analyzer = Analyzer::new(config.sample_rate() as f32, levels);
    // floats as they come, converted into a buffer made here so the callback never allocates;
    // shortcut: a callback larger than the stream's reported maximum (or than 8192 frames where the
    // host reports none, as WASAPI does) still grows it once there, raise the cap if a host does that
    let frames = match config.buffer_size() {
        cpal::SupportedBufferSize::Range { max, .. } => (*max as usize).min(8192),
        cpal::SupportedBufferSize::Unknown => 8192,
    };
    let mut floats: Vec<f32> = Vec::with_capacity(frames * channels);
    device
        .build_input_stream(
            config.into(),
            move |samples: &[T], info: &cpal::InputCallbackInfo| {
                // the samples are older than the callback by the input's latency
                let stamp = info.timestamp();
                let latency = stamp.callback.duration_since(stamp.capture);
                floats.clear();
                floats.extend(samples.iter().map(|sample| cpal::Sample::to_sample::<f32>(*sample)));
                let captured = Instant::now() - latency;
                tap.push(&floats, channels, captured);
                analyzer.process(&floats, channels, captured)
            },
            move |error| {
                // a glitch (WASAPI reports one as the stream starts) is no reason to say anything;
                // anything else has most likely stopped the input. try_lock: hosts may call this on
                // the audio thread, which must never wait; a miss (the UI reading that instant) is
                // still caught by `Levels::blocks` standing still
                if error.kind() != cpal::ErrorKind::Xrun
                    && let Ok(mut problem) = problem.try_lock()
                {
                    *problem = Some(error.to_string());
                }
            },
            None,
        )
        .map_err(|e| e.to_string())
}
