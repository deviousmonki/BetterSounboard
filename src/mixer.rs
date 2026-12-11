//! Echtzeit-Mischung: ueberlagerte Sounds und Mikrofon-Durchleitung.
//! Alles hier laeuft im Audio-Thread und alloziert dort keinen Speicher.

use crate::decode::SoundData;
use ringbuf::traits::{Consumer, Observer};
use ringbuf::HeapCons;
use std::sync::mpsc::Receiver;

/// Befehle vom Hauptthread an einen Mixer.
pub enum Cmd {
    Play { data: SoundData, gain: f32 },
    StopAll,
}

/// Ausblendzeit beim Stoppen (5 ms), verhindert Knacken.
const FADE_FRAMES: u32 = 240;

struct Voice {
    data: SoundData,
    pos: usize,
    gain: f32,
    fade_left: Option<u32>,
}

pub struct Mixer {
    rx: Receiver<Cmd>,
    voices: Vec<Voice>,
    max_voices: usize,
}

impl Mixer {
    pub fn new(rx: Receiver<Cmd>, max_voices: usize) -> Self {
        let max_voices = max_voices.max(1);
        Self {
            rx,
            voices: Vec::with_capacity(max_voices + 1),
            max_voices,
        }
    }

    fn handle_commands(&mut self) {
        while let Ok(cmd) = self.rx.try_recv() {
            match cmd {
                Cmd::Play { data, gain } => {
                    if self.voices.len() >= self.max_voices {
                        self.voices.remove(0);
                    }
                    self.voices.push(Voice {
                        data,
                        pos: 0,
                        gain,
                        fade_left: None,
                    });
                }
                Cmd::StopAll => {
                    for v in &mut self.voices {
                        if v.fade_left.is_none() {
                            v.fade_left = Some(FADE_FRAMES);
                        }
                    }
                }
            }
        }
    }

    /// Addiert alle aktiven Sounds auf `out` (Stereo, verschachtelt).
    pub fn mix_into(&mut self, out: &mut [f32]) {
        self.handle_commands();
        if self.voices.is_empty() {
            return;
        }
        for v in &mut self.voices {
            let data = &v.data[..];
            for frame in out.chunks_exact_mut(2) {
                if v.pos + 1 >= data.len() {
                    v.pos = data.len();
                    break;
                }
                let mut g = v.gain;
                if let Some(left) = v.fade_left.as_mut() {
                    if *left == 0 {
                        v.pos = data.len();
                        break;
                    }
                    g *= *left as f32 / FADE_FRAMES as f32;
                    *left -= 1;
                }
                frame[0] += data[v.pos] * g;
                frame[1] += data[v.pos + 1] * g;
                v.pos += 2;
            }
        }
        // Fertige Sounds entfernen (ohne Neuallokation).
        self.voices.retain(|v| v.pos < v.data.len());
    }

    #[cfg(test)]
    fn active(&self) -> usize {
        self.voices.len()
    }
}

/// Liest das Mikrofon aus dem Ringpuffer und gleicht dabei aus, dass
/// Mikrofon und virtuelles Kabel nie exakt gleich schnell laufen
/// (adaptives Resampling um wenige Promille, unhoerbar).
pub struct MicReader {
    cons: HeapCons<f32>,
    base_step: f64,
    frac: f64,
    hist: [f32; 4],
    target: f64,
    max_target: f64,
    fill_avg: f64,
    primed: bool,
}

impl MicReader {
    /// `in_rate`: Samplerate des Mikrofons, `out_rate`: der Ausgabe.
    pub fn new(cons: HeapCons<f32>, in_rate: u32, out_rate: u32) -> Self {
        let target = in_rate as f64 * 0.020; // 20 ms Puffer
        Self {
            cons,
            base_step: in_rate as f64 / out_rate as f64,
            frac: 0.0,
            hist: [0.0; 4],
            target,
            max_target: in_rate as f64 * 0.080,
            fill_avg: target,
            primed: false,
        }
    }

    /// Fuellt `out` (Mono) mit Mikrofon-Samples.
    pub fn read(&mut self, out: &mut [f32]) {
        let fill = self.cons.occupied_len() as f64;
        if !self.primed {
            if fill >= self.target {
                self.primed = true;
                self.fill_avg = fill;
            } else {
                out.fill(0.0);
                return;
            }
        }
        // Viel zu viel im Puffer (z.B. nach Haenger): auf Ziel zurueckspringen.
        if fill > self.target * 4.0 {
            let excess = (fill - self.target) as usize;
            self.cons.skip(excess);
            self.fill_avg = self.target;
        } else {
            self.fill_avg = self.fill_avg * 0.98 + fill * 0.02;
        }
        let err = (self.fill_avg - self.target) / self.target;
        let step = self.base_step * (1.0 + (err * 0.002).clamp(-0.003, 0.003));

        for (i, o) in out.iter_mut().enumerate() {
            while self.frac >= 1.0 {
                match self.cons.try_pop() {
                    Some(s) => {
                        self.hist = [self.hist[1], self.hist[2], self.hist[3], s];
                        self.frac -= 1.0;
                    }
                    None => {
                        // Puffer leer: Stille, neu vorpuffern, Puffer etwas vergroessern.
                        self.primed = false;
                        self.target = (self.target * 1.25).min(self.max_target);
                        out[i..].fill(0.0);
                        return;
                    }
                }
            }
            *o = hermite(&self.hist, self.frac as f32);
            self.frac += step;
        }
    }
}

/// Catmull-Rom-Interpolation zwischen hist[1] und hist[2].
#[inline]
fn hermite(y: &[f32; 4], t: f32) -> f32 {
    let c0 = y[1];
    let c1 = 0.5 * (y[2] - y[0]);
    let c2 = y[0] - 2.5 * y[1] + 2.0 * y[2] - 0.5 * y[3];
    let c3 = 0.5 * (y[3] - y[0]) + 1.5 * (y[1] - y[2]);
    ((c3 * t + c2) * t + c1) * t + c0
}

#[cfg(test)]
mod tests {
    use super::*;
    use ringbuf::traits::{Producer, Split};
    use ringbuf::HeapRb;
    use std::sync::mpsc::channel;
    use std::sync::Arc;

    #[test]
    fn overlapping_and_stop() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx, 4);
        let snd: SoundData = Arc::from(vec![0.5f32; 2000]); // 1000 Frames
        tx.send(Cmd::Play {
            data: snd.clone(),
            gain: 1.0,
        })
        .unwrap();
        tx.send(Cmd::Play {
            data: snd.clone(),
            gain: 0.5,
        })
        .unwrap();
        let mut out = vec![0.0f32; 200];
        m.mix_into(&mut out);
        assert!((out[0] - 0.75).abs() < 1e-6);
        assert_eq!(m.active(), 2);
        tx.send(Cmd::StopAll).unwrap();
        let mut out = vec![0.0f32; 2 * 480];
        m.mix_into(&mut out);
        assert!(out[0] > 0.7 && out[2 * 300] == 0.0);
        assert_eq!(m.active(), 0);
    }

    #[test]
    fn voice_limit_and_end() {
        let (tx, rx) = channel();
        let mut m = Mixer::new(rx, 2);
        let snd: SoundData = Arc::from(vec![0.1f32; 20]);
        for _ in 0..5 {
            tx.send(Cmd::Play {
                data: snd.clone(),
                gain: 1.0,
            })
            .unwrap();
        }
        let mut out = vec![0.0f32; 100];
        m.mix_into(&mut out);
        assert!((out[0] - 0.2).abs() < 1e-6);
        assert_eq!(out[20], 0.0);
        assert_eq!(m.active(), 0);
    }

    /// Mikrofon laeuft minimal schneller als die Ausgabe: der Puffer darf
    /// weder ueberlaufen noch leerlaufen.
    #[test]
    fn mic_drift_compensation() {
        let rb = HeapRb::<f32>::new(48_000);
        let (mut prod, cons) = rb.split();
        let mut reader = MicReader::new(cons, 48_000, 48_000);
        let mut out = vec![0.0f32; 480];
        let mut t = 0u64;
        let mut underruns = 0;
        // 120 s simulieren, Mikrofon 0.01 % schneller.
        let mut acc = 0.0f64;
        for _ in 0..12_000 {
            acc += 480.0 * 1.0001;
            let n = acc as usize;
            acc -= n as f64;
            for _ in 0..n {
                let _ = prod.try_push(((t as f32) * 0.01).sin());
                t += 1;
            }
            reader.read(&mut out);
            if reader.primed && out.iter().all(|v| *v == 0.0) {
                underruns += 1;
            }
        }
        let fill = reader.cons.occupied_len() as f64;
        assert!(fill < 48_000.0 * 0.05, "Puffer waechst: {fill}");
        assert!(underruns <= 1, "{underruns}");
    }

    #[test]
    fn hermite_is_exact_at_nodes() {
        let y = [0.1, 0.2, 0.7, -0.3];
        assert!((hermite(&y, 0.0) - 0.2).abs() < 1e-6);
        assert!((hermite(&y, 1.0) - 0.7).abs() < 1e-6);
    }
}
