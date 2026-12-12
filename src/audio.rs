#![cfg_attr(not(has_audio), allow(dead_code))]
//! Tiny procedural retro-terminal sound effects synthesised in memory as WAVs
//! and decoded after the first user gesture. Sound is ON by default (`M` toggles).

#[cfg(has_audio)]
use macroquad::audio::{load_sound_from_bytes, play_sound, PlaySoundParams, Sound};
#[cfg(has_audio)]
use std::sync::{Arc, Mutex};

use std::f32::consts::TAU;

const RATE: u32 = 22050;

#[derive(Clone, Copy)]
pub enum Sfx {
    Step,
    Crash,
    Teleport,
    Clear,
    Caught,
    Reject,
    Click,
}

#[cfg(has_audio)]
struct Bank {
    step: Sound,
    crash: Sound,
    teleport: Sound,
    clear: Sound,
    caught: Sound,
    reject: Sound,
    click: Sound,
}

pub struct Audio {
    pub muted: bool,
    started: bool,
    #[cfg(has_audio)]
    bank: Arc<Mutex<Option<Bank>>>,
}

impl Audio {
    pub fn new(muted: bool) -> Self {
        Audio {
            muted,
            started: false,
            #[cfg(has_audio)]
            bank: Arc::new(Mutex::new(None)),
        }
    }

    pub fn start(&mut self) {
        if self.started {
            return;
        }
        self.started = true;
        #[cfg(has_audio)]
        {
            let slot = self.bank.clone();
            macroquad::experimental::coroutines::start_coroutine(async move {
                async fn ld(data: Vec<u8>) -> Option<Sound> {
                    load_sound_from_bytes(&data).await.ok()
                }
                let bank = Bank {
                    step: ld(wav(&synth_step())).await?,
                    crash: ld(wav(&synth_crash())).await?,
                    teleport: ld(wav(&synth_teleport())).await?,
                    clear: ld(wav(&synth_clear())).await?,
                    caught: ld(wav(&synth_caught())).await?,
                    reject: ld(wav(&synth_reject())).await?,
                    click: ld(wav(&synth_click())).await?,
                };
                if let Ok(mut s) = slot.lock() {
                    *s = Some(bank);
                }
                Some(())
            });
        }
    }

    pub fn set_muted(&mut self, m: bool) {
        self.muted = m;
    }

    pub fn play(&self, sfx: Sfx) {
        if self.muted {
            return;
        }
        #[cfg(has_audio)]
        {
            let Ok(bank) = self.bank.lock() else { return };
            if let Some(b) = bank.as_ref() {
                let (s, volume) = match sfx {
                    Sfx::Step => (&b.step, 0.25),
                    Sfx::Crash => (&b.crash, 0.55),
                    Sfx::Teleport => (&b.teleport, 0.45),
                    Sfx::Clear => (&b.clear, 0.50),
                    Sfx::Caught => (&b.caught, 0.55),
                    Sfx::Reject => (&b.reject, 0.30),
                    Sfx::Click => (&b.click, 0.30),
                };
                play_sound(s, PlaySoundParams { looped: false, volume });
            }
        }
        #[cfg(not(has_audio))]
        let _ = sfx;
    }
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn samples(secs: f32) -> usize {
    (secs * RATE as f32) as usize
}

fn t_of(i: usize) -> f32 {
    i as f32 / RATE as f32
}

fn synth_step() -> Vec<f32> {
    (0..samples(0.04))
        .map(|i| {
            let t = t_of(i);
            let f = 420.0 + 1800.0 * t;
            (TAU * f * t).sin() * (-t * 85.0).exp() * 0.55
        })
        .collect()
}

fn synth_crash() -> Vec<f32> {
    let mut n = Noise(0x4567_89AB);
    let mut lp = 0.0;
    (0..samples(0.24))
        .map(|i| {
            let t = t_of(i);
            lp += (n.next() - lp) * (0.18 + 0.45 * (-t * 14.0).exp());
            let thump = (TAU * (120.0 - 180.0 * t).max(45.0) * t).sin() * (-t * 16.0).exp();
            (lp * 1.3 * (-t * 11.0).exp() + thump * 0.7).clamp(-1.0, 1.0)
        })
        .collect()
}

fn synth_teleport() -> Vec<f32> {
    (0..samples(0.22))
        .map(|i| {
            let t = t_of(i);
            let env = (t / 0.015).min(1.0) * (-t * 9.0).exp();
            let f = 320.0 + 2600.0 * t + 60.0 * (TAU * 38.0 * t).sin();
            (TAU * f * t).sin() * env * 0.55
        })
        .collect()
}

fn synth_clear() -> Vec<f32> {
    let notes = [523.25f32, 659.25, 783.99, 1046.5];
    let total = samples(0.55);
    let mut out = vec![0.0f32; total];
    for (k, &f) in notes.iter().enumerate() {
        let start = samples(0.085 * k as f32);
        for (i, slot) in out.iter_mut().enumerate().skip(start) {
            let t = t_of(i - start);
            let env = (t / 0.005).min(1.0) * (-t * 8.5).exp();
            *slot += ((TAU * f * t).sin() + 0.3 * (TAU * f * 2.0 * t).sin()) * 0.28 * env;
        }
    }
    for s in &mut out {
        *s = s.clamp(-1.0, 1.0);
    }
    out
}

fn synth_caught() -> Vec<f32> {
    (0..samples(0.48))
        .map(|i| {
            let t = t_of(i);
            let env = (t / 0.01).min(1.0) * ((0.48 - t) / 0.14).clamp(0.0, 1.0);
            let f = (210.0 - 240.0 * t).max(65.0);
            let saw = 0.6 * (TAU * f * t).sin() + 0.3 * (TAU * f * 2.0 * t).sin() + 0.15 * (TAU * f * 3.0 * t).sin();
            (saw * env * 0.55).clamp(-1.0, 1.0)
        })
        .collect()
}

fn synth_reject() -> Vec<f32> {
    (0..samples(0.09))
        .map(|i| {
            let t = t_of(i);
            let gate = if t < 0.038 || t > 0.052 { 1.0 } else { 0.0 };
            (TAU * 165.0 * t).sin() * gate * (-t * 14.0).exp() * 0.5
        })
        .collect()
}

fn synth_click() -> Vec<f32> {
    (0..samples(0.04))
        .map(|i| {
            let t = t_of(i);
            (TAU * 1250.0 * t).sin() * (-t * 90.0).exp() * 0.5
        })
        .collect()
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let x = (s.clamp(-1.0, 1.0) * 32000.0) as i16;
        v.extend_from_slice(&x.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wavs_are_well_formed() {
        for s in [
            synth_step(),
            synth_crash(),
            synth_teleport(),
            synth_clear(),
            synth_caught(),
            synth_reject(),
            synth_click(),
        ] {
            let w = wav(&s);
            assert_eq!(&w[0..4], b"RIFF");
            assert_eq!(w.len(), 44 + s.len() * 2);
            assert!(s.iter().all(|x| x.is_finite()));
        }
    }
}
