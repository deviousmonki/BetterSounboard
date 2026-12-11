//! Audio-Geraete (WASAPI ueber cpal): Ausgabe ins virtuelle Kabel (Discord),
//! Ausgabe auf das Headset (selbst hoeren) und Mikrofon-Aufnahme.

use crate::config::AudioConfig;
use crate::decode::{SoundData, RATE};
use crate::log;
use crate::mixer::{Cmd, MicReader, Mixer};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Device, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use ringbuf::traits::{Producer, Split};
use ringbuf::HeapRb;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

pub struct AudioEngine {
    _streams: Vec<Stream>,
    cable: Option<Sender<Cmd>>,
    monitor: Option<Sender<Cmd>>,
    discord_volume: f32,
    monitor_volume: f32,
    /// Wird gesetzt, wenn ein Geraet wegfaellt (z.B. Headset abgesteckt).
    pub failed: Arc<AtomicBool>,
}

impl AudioEngine {
    /// Eine Engine ohne Geraete (z.B. wenn alles fehlschlaegt).
    pub fn empty() -> Self {
        Self {
            _streams: Vec::new(),
            cable: None,
            monitor: None,
            discord_volume: 1.0,
            monitor_volume: 1.0,
            failed: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Oeffnet alle Geraete laut Config. Probleme werden als Warnungen
    /// zurueckgegeben, das Soundboard laeuft dann eingeschraenkt weiter.
    pub fn build(cfg: &AudioConfig, max_voices: usize) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let mut engine = Self::empty();
        engine.discord_volume = cfg.discord_volume;
        engine.monitor_volume = cfg.monitor_volume;
        let host = cpal::default_host();
        log_devices(&host);

        // --- Virtuelles Kabel (fuer Discord) ---------------------------------
        let cable_dev = if cfg.virtual_cable.trim().is_empty() {
            warnings.push("virtual_cable ist leer - Discord hoert keine Sounds.".into());
            None
        } else {
            let d = find_device(&host, &cfg.virtual_cable, false);
            if d.is_none() {
                warnings.push(format!(
                    "Virtuelles Kabel \"{}\" nicht gefunden. Ist VB-Audio Virtual Cable installiert?",
                    cfg.virtual_cable
                ));
            }
            d
        };

        // --- Mikrofon ---------------------------------------------------------
        let mut mic_reader = None;
        if cfg.mic_passthrough && cable_dev.is_some() {
            match open_mic(&host, cfg, &engine.failed, &mut warnings) {
                Some((stream, reader)) => {
                    engine._streams.push(stream);
                    mic_reader = Some(reader);
                }
                None => warnings.push("Mikrofon-Durchleitung ist aus - deine Stimme kommt nicht im Kabel an!".into()),
            }
        }

        if let Some(dev) = cable_dev {
            let (tx, rx) = channel();
            let mut mixer = Mixer::new(rx, max_voices);
            let mic_vol = cfg.mic_volume;
            let mut mono: Vec<f32> = vec![0.0; 4096];
            let render = move |buf: &mut [f32]| {
                if let Some(reader) = mic_reader.as_mut() {
                    let frames = buf.len() / 2;
                    if mono.len() < frames {
                        mono.resize(frames, 0.0);
                    }
                    let m = &mut mono[..frames];
                    reader.read(m);
                    for (frame, s) in buf.chunks_exact_mut(2).zip(m.iter()) {
                        let v = s * mic_vol;
                        frame[0] = v;
                        frame[1] = v;
                    }
                }
                mixer.mix_into(buf);
            };
            match open_output(&dev, render, &engine.failed) {
                Ok(s) => {
                    log!("Ausgabe Discord: {dev}");
                    engine._streams.push(s);
                    engine.cable = Some(tx);
                }
                Err(e) => warnings.push(format!("Kann \"{dev}\" nicht oeffnen: {e}")),
            }
        }

        // --- Selbst hoeren ----------------------------------------------------
        if cfg.monitor_enabled {
            let dev = if cfg.monitor_device.trim().is_empty() {
                host.default_output_device()
            } else {
                let d = find_device(&host, &cfg.monitor_device, false);
                if d.is_none() {
                    warnings.push(format!(
                        "Ausgabegeraet \"{}\" nicht gefunden, verwende Windows-Standard.",
                        cfg.monitor_device
                    ));
                }
                d.or_else(|| host.default_output_device())
            };
            match dev {
                Some(dev) if is_cable(&dev) => warnings.push(format!(
                    "Die Windows-Standardausgabe ist \"{dev}\". Bitte dein Headset als Standard \
                     setzen oder monitor_device angeben, sonst hoerst du die Sounds nicht."
                )),
                Some(dev) => {
                    let (tx, rx) = channel();
                    let mut mixer = Mixer::new(rx, max_voices);
                    match open_output(&dev, move |buf: &mut [f32]| mixer.mix_into(buf), &engine.failed) {
                        Ok(s) => {
                            log!("Ausgabe selbst hoeren: {dev}");
                            engine._streams.push(s);
                            engine.monitor = Some(tx);
                        }
                        Err(e) => warnings.push(format!("Kann \"{dev}\" nicht oeffnen: {e}")),
                    }
                }
                None => warnings.push("Kein Ausgabegeraet zum Selbsthoeren gefunden.".into()),
            }
        }

        (engine, warnings)
    }

    pub fn play(&self, data: &SoundData, volume: f32) {
        if let Some(tx) = &self.cable {
            let _ = tx.send(Cmd::Play {
                data: data.clone(),
                gain: volume * self.discord_volume,
            });
        }
        if let Some(tx) = &self.monitor {
            let _ = tx.send(Cmd::Play {
                data: data.clone(),
                gain: volume * self.monitor_volume,
            });
        }
    }

    pub fn stop_all(&self) {
        for tx in [&self.cable, &self.monitor].into_iter().flatten() {
            let _ = tx.send(Cmd::StopAll);
        }
    }
}

/// Namen aller Geraete. Aendert sich diese Liste, lohnt ein neuer Verbindungsversuch.
pub fn device_signature() -> Vec<String> {
    let host = cpal::default_host();
    let mut v = Vec::new();
    if let Ok(it) = host.input_devices() {
        v.extend(it.map(|d| format!("in:{d}")));
    }
    if let Ok(it) = host.output_devices() {
        v.extend(it.map(|d| format!("out:{d}")));
    }
    v.sort();
    v
}

fn is_cable(dev: &Device) -> bool {
    dev.to_string().to_lowercase().contains("cable")
}

fn log_devices(host: &cpal::Host) {
    let names = |r: Result<_, _>| -> String {
        match r {
            Ok(it) => {
                let v: Vec<String> = Iterator::map(it, |d: Device| format!("\"{d}\"")).collect();
                v.join(", ")
            }
            Err(e) => format!("Fehler: {e}"),
        }
    };
    log!("Eingabegeraete: {}", names(host.input_devices()));
    log!("Ausgabegeraete: {}", names(host.output_devices()));
}

fn find_device(host: &cpal::Host, name: &str, input: bool) -> Option<Device> {
    let needle = name.trim().to_lowercase();
    let devices = if input {
        host.input_devices()
    } else {
        host.output_devices()
    };
    let devices: Vec<Device> = devices.ok()?.collect();
    // Exakter Name bevorzugt, sonst Teilstring.
    if let Some(d) = devices.iter().find(|d| d.to_string().to_lowercase() == needle) {
        return Some(d.clone());
    }
    devices
        .into_iter()
        .find(|d| d.to_string().to_lowercase().contains(&needle))
}

fn error_handler(failed: &Arc<AtomicBool>, what: &'static str) -> impl FnMut(cpal::Error) + Send + 'static {
    let failed = failed.clone();
    move |err: cpal::Error| match err.kind() {
        ErrorKind::Xrun | ErrorKind::RealtimeDenied => {}
        _ => {
            log!("Audiofehler ({what}): {err}");
            failed.store(true, Ordering::Relaxed);
        }
    }
}

/// Oeffnet ein Ausgabegeraet mit 48 kHz. `render` bekommt einen leeren
/// Stereo-Puffer und fuellt ihn.
fn open_output<F>(dev: &Device, render: F, failed: &Arc<AtomicBool>) -> Result<Stream, String>
where
    F: FnMut(&mut [f32]) + Send + 'static,
{
    let def = dev.default_output_config().map_err(|e| e.to_string())?;
    let channels = def.channels().max(1);
    let config = StreamConfig {
        channels,
        sample_rate: RATE,
        buffer_size: BufferSize::Default,
    };
    // Windows wandelt das Format bei Bedarf selbst um (AUTOCONVERTPCM),
    // f32 funktioniert also praktisch immer. Sonst das native Format probieren.
    let mut render = Some(render);
    let first = build_output::<f32, F>(dev, config, channels, render.take().unwrap(), failed);
    let stream = match first {
        Ok(s) => s,
        Err((e, r)) => {
            let r = r.ok_or_else(|| e.clone())?;
            match def.sample_format() {
                SampleFormat::I16 => build_output::<i16, F>(dev, config, channels, r, failed).map_err(|(e, _)| e)?,
                SampleFormat::I32 => build_output::<i32, F>(dev, config, channels, r, failed).map_err(|(e, _)| e)?,
                _ => return Err(e),
            }
        }
    };
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}

type BuildResult<F> = Result<Stream, (String, Option<F>)>;

fn build_output<T, F>(
    dev: &Device,
    config: StreamConfig,
    channels: u16,
    render: F,
    failed: &Arc<AtomicBool>,
) -> BuildResult<F>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
    F: FnMut(&mut [f32]) + Send + 'static,
{
    // Den Renderer in ein geteiltes Feld legen, damit er bei einem Fehlschlag
    // fuer den zweiten Versuch zurueckgegeben werden kann.
    let slot = Arc::new(std::sync::Mutex::new(Some(render)));
    let slot_cb = slot.clone();
    let mut render_local: Option<F> = None;
    let mut scratch: Vec<f32> = vec![0.0; 8192];
    let ch = channels as usize;
    let result = dev.build_output_stream::<T, _, _>(
        config,
        move |data: &mut [T], _| {
            if render_local.is_none() {
                render_local = slot_cb.lock().ok().and_then(|mut g| g.take());
            }
            let frames = data.len() / ch;
            if scratch.len() < frames * 2 {
                scratch.resize(frames * 2, 0.0);
            }
            let buf = &mut scratch[..frames * 2];
            buf.fill(0.0);
            if let Some(r) = render_local.as_mut() {
                r(buf);
            }
            for (out, st) in data.chunks_exact_mut(ch).zip(buf.chunks_exact(2)) {
                let l = st[0].clamp(-1.0, 1.0);
                let r = st[1].clamp(-1.0, 1.0);
                if ch == 1 {
                    out[0] = T::from_sample(0.5 * (l + r));
                } else {
                    out[0] = T::from_sample(l);
                    out[1] = T::from_sample(r);
                    for o in &mut out[2..] {
                        *o = T::EQUILIBRIUM;
                    }
                }
            }
        },
        error_handler(failed, "Ausgabe"),
        None,
    );
    match result {
        Ok(s) => Ok(s),
        Err(e) => {
            let r = slot.lock().ok().and_then(|mut g| g.take());
            Err((e.to_string(), r))
        }
    }
}

fn open_mic(
    host: &cpal::Host,
    cfg: &AudioConfig,
    failed: &Arc<AtomicBool>,
    warnings: &mut Vec<String>,
) -> Option<(Stream, MicReader)> {
    let dev = if cfg.microphone.trim().is_empty() {
        host.default_input_device()
    } else {
        let d = find_device(host, &cfg.microphone, true);
        if d.is_none() {
            warnings.push(format!(
                "Mikrofon \"{}\" nicht gefunden, verwende Windows-Standard.",
                cfg.microphone
            ));
        }
        d.or_else(|| host.default_input_device())
    }?;
    if is_cable(&dev) {
        // Sonst wuerde das Kabel in sich selbst zurueckgespeist (Rueckkopplung).
        warnings.push(format!(
            "Als Mikrofon wurde \"{dev}\" gewaehlt. Bitte in Windows dein echtes Mikrofon als \
             Standard setzen oder \"microphone\" in der Config angeben."
        ));
        return None;
    }
    let def = match dev.default_input_config() {
        Ok(d) => d,
        Err(e) => {
            warnings.push(format!("Mikrofon \"{dev}\": {e}"));
            return None;
        }
    };
    let rate = def.sample_rate();
    let channels = def.channels().max(1) as usize;
    let config: StreamConfig = def.config();
    let rb = HeapRb::<f32>::new((rate as usize / 2).max(4096));
    let (prod, cons) = rb.split();
    let res = match def.sample_format() {
        SampleFormat::F32 => build_input::<f32>(&dev, config, channels, prod, failed),
        SampleFormat::I16 => build_input::<i16>(&dev, config, channels, prod, failed),
        SampleFormat::I32 => build_input::<i32>(&dev, config, channels, prod, failed),
        SampleFormat::U16 => build_input::<u16>(&dev, config, channels, prod, failed),
        SampleFormat::U8 => build_input::<u8>(&dev, config, channels, prod, failed),
        f => Err(format!("Sampleformat {f} wird nicht unterstuetzt")),
    };
    match res.and_then(|s| s.play().map(|_| s).map_err(|e| e.to_string())) {
        Ok(stream) => {
            log!("Mikrofon: {dev} ({rate} Hz, {channels} Kanaele)");
            Some((stream, MicReader::new(cons, rate, RATE)))
        }
        Err(e) => {
            warnings.push(format!("Kann Mikrofon \"{dev}\" nicht oeffnen: {e}"));
            None
        }
    }
}

fn build_input<T>(
    dev: &Device,
    config: StreamConfig,
    channels: usize,
    mut prod: ringbuf::HeapProd<f32>,
    failed: &Arc<AtomicBool>,
) -> Result<Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let scale = 1.0 / channels as f32;
    dev.build_input_stream::<T, _, _>(
        config,
        move |data: &[T], _| {
            for frame in data.chunks_exact(channels) {
                let sum: f32 = frame.iter().map(|s| s.to_sample::<f32>()).sum();
                let _ = prod.try_push(sum * scale);
            }
        },
        error_handler(failed, "Mikrofon"),
        None,
    )
    .map_err(|e| e.to_string())
}
