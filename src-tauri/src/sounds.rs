//! Sons de feedback synthétisés (WAV PCM16 en mémoire) + PlaySound winmm.
//! Aucun fichier embarqué — chaque son est généré par oscillateur avec fade.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(true);
static VOLUME: AtomicU32 = AtomicU32::new(70); // 0..=100

pub fn configure(enabled: bool, volume: u32) {
    ENABLED.store(enabled, Ordering::Relaxed);
    VOLUME.store(volume.clamp(0, 100), Ordering::Relaxed);
}

#[derive(Clone, Copy, PartialEq)]
pub enum SoundKind {
    Start,
    Stop,
    Done,
    Reject,
    /// Système suspendu (descente lente).
    Pause,
    /// Système réactivé (montée lente).
    Resume,
}

/// Génère un WAV PCM16 mono 16 kHz d'un glissando `from`→`to` Hz (durée ms).
fn wav_sweep(from: f32, to: f32, ms: u32) -> Vec<u8> {
    let rate = 16000u32;
    let n = (rate * ms / 1000) as usize;
    let vol = VOLUME.load(Ordering::Relaxed) as f32 / 100.0;
    let mut samples = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / rate as f32;
        let progress = i as f32 / n as f32;
        let freq = from + (to - from) * progress;
        let env = (progress * (1.0 - progress) * 4.0).min(1.0); // fade in/out
        let s = (t * freq * std::f32::consts::TAU).sin() * env * vol;
        samples.push((s * 32767.0) as i16);
    }
    let mut wav = Vec::with_capacity(44 + n * 2);
    // Header RIFF standard 44 octets, mono 16 bits.
    let byte_len = (n * 2) as u32;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + byte_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&byte_len.to_le_bytes());
    for s in samples {
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}

/// Joue le son de manière asynchrone (thread dédié, buffer possédé).
pub fn play(kind: SoundKind) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let wav = match kind {
        SoundKind::Start => wav_sweep(440.0, 880.0, 130),
        SoundKind::Stop => wav_sweep(660.0, 330.0, 130),
        SoundKind::Done => wav_sweep(523.0, 1046.0, 220),
        SoundKind::Reject => wav_sweep(220.0, 160.0, 150),
        SoundKind::Pause => wav_sweep(587.0, 294.0, 260),
        SoundKind::Resume => wav_sweep(294.0, 587.0, 260),
    };
    // Thread dédié + lecture synchrone : le thread possède le buffer, qui
    // vit donc toute la lecture. Un nouveau son peut démarrer en parallèle.
    std::thread::Builder::new()
        .name("sound-play".into())
        .spawn(move || {
            use windows::core::PCWSTR;
            use windows::Win32::Media::Audio::{PlaySoundW, SND_FLAGS};
            unsafe {
                let _ = PlaySoundW(
                    PCWSTR::from_raw(wav.as_ptr() as _),
                    None,
                    SND_FLAGS(0x00000004), // SND_MEMORY (SND_SYNC = 0)
                );
            }
        })
        .ok();
}
