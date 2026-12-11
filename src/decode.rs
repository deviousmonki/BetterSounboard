//! Laedt mp3/wav/ogg und wandelt sie einmalig in Stereo, 48 kHz, f32 um.
//! Beim Abspielen muss dann nichts mehr dekodiert werden.

use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// Interne Samplerate aller Sounds und Ausgaben.
pub const RATE: u32 = 48_000;

/// Maximal 10 Minuten pro Sound (Schutz vor versehentlich riesigen Dateien).
const MAX_SECONDS: usize = 600;

/// Stereo-Samples (L, R, L, R, ...) mit [`RATE`] Hz.
pub type SoundData = Arc<[f32]>;

pub fn load(path: &Path) -> Result<SoundData, String> {
    let file = File::open(path).map_err(|e| format!("kann {} nicht oeffnen: {e}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| format!("{}: Format nicht unterstuetzt ({e})", path.display()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| format!("{}: keine Audiospur", path.display()))?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| format!("{}: unbekannter Codec", path.display()))?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(|e| format!("{}: Codec nicht unterstuetzt ({e})", path.display()))?;

    let mut stereo: Vec<f32> = Vec::new();
    let mut rate: u32 = 0;
    let mut chunk: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("{}: Lesefehler ({e})", path.display())),
        };
        if packet.track_id != track_id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(Error::DecodeError(_)) | Err(Error::IoError(_)) => continue,
            Err(e) => return Err(format!("{}: Dekodierfehler ({e})", path.display())),
        };
        let spec = buf.spec();
        let channels = spec.channels().count().max(1);
        if rate == 0 {
            rate = spec.rate();
        }
        buf.copy_to_vec_interleaved(&mut chunk);
        for frame in chunk.chunks_exact(channels) {
            let (l, r) = if channels == 1 {
                (frame[0], frame[0])
            } else {
                (frame[0], frame[1])
            };
            stereo.push(l);
            stereo.push(r);
        }
        if rate > 0 && stereo.len() / 2 > MAX_SECONDS * rate as usize {
            return Err(format!("{}: laenger als {} Minuten", path.display(), MAX_SECONDS / 60));
        }
    }
    if stereo.is_empty() || rate == 0 {
        return Err(format!("{}: enthaelt keine Audiodaten", path.display()));
    }
    let out = if rate == RATE {
        stereo
    } else {
        resample_stereo(&stereo, rate, RATE)
    };
    Ok(out.into())
}

/// Hochwertiges Resampling (gefensterter Sinc, offline beim Laden).
pub fn resample_stereo(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    const HALF_TAPS: i64 = 24;
    let in_frames = input.len() / 2;
    if in_frames == 0 || from == to {
        return input.to_vec();
    }
    let ratio = to as f64 / from as f64;
    let out_frames = ((in_frames as f64) * ratio).ceil() as usize;
    // Beim Herunterrechnen Grenzfrequenz absenken, um Aliasing zu vermeiden.
    let cutoff = ratio.min(1.0) * 0.97;
    let step = 1.0 / ratio;
    let mut out = Vec::with_capacity(out_frames * 2);
    for n in 0..out_frames {
        let pos = n as f64 * step;
        let center = pos.floor() as i64;
        let mut l = 0.0f64;
        let mut r = 0.0f64;
        let mut wsum = 0.0f64;
        for k in (center - HALF_TAPS + 1)..=(center + HALF_TAPS) {
            let x = pos - k as f64;
            let w = sinc(x * cutoff) * blackman(x / HALF_TAPS as f64);
            wsum += w;
            if k >= 0 && (k as usize) < in_frames {
                let i = k as usize * 2;
                l += input[i] as f64 * w;
                r += input[i + 1] as f64 * w;
            }
        }
        let norm = if wsum.abs() > 1e-9 { 1.0 / wsum } else { 0.0 };
        out.push((l * norm) as f32);
        out.push((r * norm) as f32);
    }
    out
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// Blackman-Fenster fuer x in [-1, 1].
fn blackman(x: f64) -> f64 {
    if x.abs() >= 1.0 {
        return 0.0;
    }
    let t = std::f64::consts::PI * (x + 1.0);
    0.42 - 0.5 * t.cos() + 0.08 * (2.0 * t).cos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write_wav(path: &Path, rate: u32, channels: u16, samples: &[i16]) {
        let mut f = File::create(path).unwrap();
        let data_len = (samples.len() * 2) as u32;
        f.write_all(b"RIFF").unwrap();
        f.write_all(&(36 + data_len).to_le_bytes()).unwrap();
        f.write_all(b"WAVEfmt ").unwrap();
        f.write_all(&16u32.to_le_bytes()).unwrap();
        f.write_all(&1u16.to_le_bytes()).unwrap();
        f.write_all(&channels.to_le_bytes()).unwrap();
        f.write_all(&rate.to_le_bytes()).unwrap();
        f.write_all(&(rate * channels as u32 * 2).to_le_bytes()).unwrap();
        f.write_all(&(channels * 2).to_le_bytes()).unwrap();
        f.write_all(&16u16.to_le_bytes()).unwrap();
        f.write_all(b"data").unwrap();
        f.write_all(&data_len.to_le_bytes()).unwrap();
        for s in samples {
            f.write_all(&s.to_le_bytes()).unwrap();
        }
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("bsb-tests");
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn loads_mono_wav_at_48k() {
        let p = tmp("mono48.wav");
        let samples: Vec<i16> = (0..4800).map(|i| ((i as f32 * 0.05).sin() * 16000.0) as i16).collect();
        write_wav(&p, 48_000, 1, &samples);
        let d = load(&p).unwrap();
        assert_eq!(d.len(), 4800 * 2);
        assert_eq!(d[200], d[201]); // mono -> beide Kanaele gleich
        assert!((d[200] - samples[100] as f32 / 32768.0).abs() < 1e-4);
    }

    #[test]
    fn resamples_44k_stereo() {
        let p = tmp("st44.wav");
        let mut samples = Vec::new();
        for i in 0..44_100 {
            let v = ((i as f32) * 2.0 * std::f32::consts::PI * 440.0 / 44_100.0).sin();
            samples.push((v * 10000.0) as i16);
            samples.push((-v * 10000.0) as i16);
        }
        write_wav(&p, 44_100, 2, &samples);
        let d = load(&p).unwrap();
        let frames = d.len() / 2;
        assert!((frames as i64 - 48_000).abs() <= 2, "{frames}");
        // Amplitude bleibt erhalten (Sinus mit ~0.305 Spitze)
        let peak = d
            .iter()
            .step_by(2)
            .skip(1000)
            .take(40_000)
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.305).abs() < 0.01, "{peak}");
        // Rechter Kanal ist invertiert
        assert!((d[20_000] + d[20_001]).abs() < 1e-3);
    }

    #[test]
    fn missing_file_errors() {
        assert!(load(Path::new("/gibt/es/nicht.mp3")).is_err());
    }
}

#[cfg(test)]
mod real_file_tests {
    /// Prueft echte mp3/ogg/wav-Dateien, falls BSB_TEST_SOUNDS gesetzt ist.
    #[test]
    fn decode_real_files() {
        let Ok(dir) = std::env::var("BSB_TEST_SOUNDS") else {
            return;
        };
        for name in ["t.mp3", "t.ogg", "t.wav"] {
            let p = std::path::Path::new(&dir).join(name);
            let d = super::load(&p).unwrap_or_else(|e| panic!("{e}"));
            let secs = d.len() as f32 / 2.0 / super::RATE as f32;
            let peak = d.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            eprintln!("{name}: {secs:.3} s, Spitze {peak:.3}");
            assert!((secs - 2.0).abs() < 0.08, "{name}: {secs}");
            assert!(peak > 0.05 && peak <= 1.01, "{name}: {peak}");
        }
    }
}
