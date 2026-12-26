//! Heure locale (libc) et lecture des sons (cpal) hors Windows.

use super::Local;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::time::Duration;

pub fn utc_to_local(secs: i64) -> Local {
    // SAFETY: `tm` est un simple agrégat d'entiers (et un pointeur nul
    // accepté) que `localtime_r` remplit.
    let tm = unsafe {
        let t = secs as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    Local {
        year: tm.tm_year + 1900,
        month: tm.tm_mon as u32 + 1,
        day: tm.tm_mday as u32,
        hour: tm.tm_hour as u32,
        minute: tm.tm_min as u32,
        second: tm.tm_sec as u32,
    }
}

pub fn local_now() -> Local {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    utc_to_local(secs as i64)
}

/// Joue un WAV PCM16 mono (en-tête de 44 octets) jusqu'au bout.
pub fn play_wav(wav: &[u8], rate: u32) -> Result<(), String> {
    let pcm: Vec<f32> = wav[44..]
        .chunks_exact(2)
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0)
        .collect();
    let device = cpal::default_host().default_output_device().ok_or("aucune sortie audio")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let channels = config.channels() as usize;
    let step = rate as f32 / config.sample_rate().0 as f32;
    let length = Duration::from_secs_f32(pcm.len() as f32 / rate as f32);
    let mut at = 0.0f32;
    let stream = device
        .build_output_stream(
            &config.into(),
            move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                for frame in out.chunks_mut(channels) {
                    let i = at as usize;
                    let a = pcm.get(i).copied().unwrap_or(0.0);
                    let b = pcm.get(i + 1).copied().unwrap_or(0.0);
                    frame.fill(a + (b - a) * at.fract());
                    at += step;
                }
            },
            |e| log::warn!("son : {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    // Marge : la dernière tranche est encore dans le tampon de la carte son.
    std::thread::sleep(length + Duration::from_millis(80));
    Ok(())
}
