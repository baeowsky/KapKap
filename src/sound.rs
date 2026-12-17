//! Delikatny dzwonek generowany w pamięci (żadnych plików audio).

use std::f32::consts::TAU;

const RATE: u32 = 44_100;

/// Plik WAV (mono, 16 bit) z dwoma miękkimi nutami; `volume` 0..=100.
pub fn chime_wav(volume: u32) -> Vec<u8> {
    let samples = (RATE as f32 * 2.2) as u32;
    // Kwadrat, żeby suwak brzmiał w miarę liniowo dla ucha.
    let gain = (volume.min(100) as f32 / 100.0).powi(2) * 0.85;

    let data_len = samples * 2;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());

    for i in 0..samples {
        let t = i as f32 / RATE as f32;
        let v = note(t, 0.0, 659.25) + note(t, 0.45, 880.0);
        // Wyciszenie końcówki, żeby nie było "pyknięcia".
        let tail = ((samples - i) as f32 / (RATE as f32 * 0.1)).min(1.0);
        let s = (v * 0.5 * gain * tail).clamp(-1.0, 1.0);
        wav.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
    }
    wav
}

fn note(t: f32, start: f32, freq: f32) -> f32 {
    let t = t - start;
    if t < 0.0 {
        return 0.0;
    }
    let env = (t / 0.03).min(1.0) * (-t * 2.8).exp();
    env * ((TAU * freq * t).sin() + 0.2 * (TAU * freq * 2.0 * t).sin())
}
