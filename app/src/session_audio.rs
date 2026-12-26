//! Capture audio du mode Session : son du PC (loopback WASAPI) et, en option,
//! le micro, mixés en 16 kHz mono.
//!
//! Loopback : sous WASAPI, cpal active le mode loopback quand on ouvre un flux
//! d'ENTRÉE sur un périphérique de SORTIE, on capte ce qui sort des
//! haut-parleurs / du casque, sans pilote virtuel.
//!
//! Piège : en loopback, Windows n'envoie AUCUN paquet tant que rien ne joue.
//! Le mixeur ne peut donc pas attendre que les deux flux soient alignés : si
//! l'un prend trop d'avance, l'autre est complété par du silence.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::audio::Downsampler;

/// Source d'une session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SessionSource {
    /// Son du PC uniquement (le micro n'est pas capté).
    Pc,
    /// Son du PC + micro (casque indispensable, sinon double captation).
    Both,
    /// Micro seul : là où le son du PC ne peut pas être capté (macOS).
    Mic,
}

impl SessionSource {
    pub fn parse(s: &str) -> Self {
        if !crate::platform::PC_SOUND {
            Self::Mic
        } else if s == "both" {
            Self::Both
        } else {
            Self::Pc
        }
    }
}

/// Avance max (en échantillons 16 kHz) d'un flux sur l'autre avant de
/// compléter le retardataire par du silence : 0,5 s.
const MAX_SKEW: usize = 8_000;

type Sink = Arc<Mutex<Vec<f32>>>;
type LevelFn = Arc<dyn Fn(f32) + Send + Sync>;

pub struct SessionCapture {
    stop_tx: mpsc::Sender<()>,
    pc: Sink,
    mic: Option<Sink>,
    join: Mutex<Option<JoinHandle<()>>>,
}

/// Ouvre un flux d'entrée sur `device` (loopback si c'est un périphérique de
/// sortie) qui pousse du 16 kHz mono dans `sink`.
fn open_stream(
    device: &cpal::Device,
    config: cpal::SupportedStreamConfig,
    sink: Sink,
    on_level: Option<LevelFn>,
) -> Result<cpal::Stream, String> {
    let rate = config.sample_rate().0;
    let channels = (config.channels() as usize).max(1);
    let mut to16k = Downsampler::new(rate, 16_000);
    let stream = device
        .build_input_stream(
            &config.into(),
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                let frames = data.len() / channels;
                let mut mono = Vec::with_capacity(frames);
                for f in 0..frames {
                    let sum: f32 = data[f * channels..(f + 1) * channels].iter().sum();
                    mono.push(sum / channels as f32);
                }
                if let Some(cb) = &on_level {
                    let rms = (mono.iter().map(|s| s * s).sum::<f32>() / mono.len().max(1) as f32).sqrt();
                    cb(rms);
                }
                let chunk = to16k.push(&mono);
                sink.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend_from_slice(&chunk);
            },
            |e| log::warn!("session audio stream error: {e}"),
            None,
        )
        .map_err(|e| format!("Ouverture du flux impossible : {e}"))?;
    stream.play().map_err(|e| format!("Démarrage du flux impossible : {e}"))?;
    Ok(stream)
}

impl SessionCapture {
    /// Démarre la capture. `mic_name` vide = micro par défaut (mode Both).
    /// `on_level` reçoit le niveau du son du PC (indicateur dans l'UI).
    pub fn start(source: SessionSource, mic_name: String, on_level: LevelFn) -> Result<Self, String> {
        let pc: Sink = Arc::new(Mutex::new(Vec::new()));
        let mic: Option<Sink> = (source == SessionSource::Both).then(|| Arc::new(Mutex::new(Vec::new())));
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (pc_t, mic_t) = (Arc::clone(&pc), mic.clone());

        // Les flux cpal ne sont pas Send sous Windows : ils vivent dans ce thread.
        let join = std::thread::Builder::new()
            .name("session-capture".into())
            .spawn(move || {
                let built = (|| -> Result<Vec<cpal::Stream>, String> {
                    let host = cpal::default_host();
                    let mic_device = || {
                        if mic_name.is_empty() {
                            return host.default_input_device().ok_or_else(|| "Aucun micro détecté".to_string());
                        }
                        host.input_devices()
                            .map_err(|e| format!("Enum micros : {e}"))?
                            .find(|d| d.name().map(|n| n == mic_name).unwrap_or(false))
                            .ok_or_else(|| format!("Micro introuvable : {mic_name}"))
                    };
                    let mic_config = |d: &cpal::Device| {
                        d.default_input_config().map_err(|e| format!("Config micro indisponible : {e}"))
                    };
                    if source == SessionSource::Mic {
                        let dev = mic_device()?;
                        return Ok(vec![open_stream(&dev, mic_config(&dev)?, pc_t, Some(on_level))?]);
                    }
                    let out = host
                        .default_output_device()
                        .ok_or("Aucun périphérique de sortie audio")?;
                    let out_cfg = out
                        .default_output_config()
                        .map_err(|e| format!("Config de sortie indisponible : {e}"))?;
                    let mut streams = vec![open_stream(&out, out_cfg, pc_t, Some(on_level))?];
                    if let Some(mic_sink) = mic_t {
                        let dev = mic_device()?;
                        streams.push(open_stream(&dev, mic_config(&dev)?, mic_sink, None)?);
                    }
                    Ok(streams)
                })();
                match built {
                    Ok(streams) => {
                        let _ = ready_tx.send(Ok(()));
                        let _ = stop_rx.recv();
                        drop(streams);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| format!("Thread capture session : {e}"))?;

        ready_rx
            .recv()
            .map_err(|e| format!("Thread capture session interrompu : {e}"))??;
        Ok(Self { stop_tx, pc, mic, join: Mutex::new(Some(join)) })
    }

    /// Retire l'audio disponible, mixé en 16 kHz mono.
    pub fn take(&self) -> Vec<f32> {
        let mut pc = self.pc.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(mic) = &self.mic else {
            return std::mem::take(&mut *pc);
        };
        let mut mic = mic.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        mix_drain(&mut pc, &mut mic)
    }

    /// Arrête la capture et rend le reliquat (mixé).
    pub fn stop(self) -> Vec<f32> {
        let _ = self.stop_tx.send(());
        if let Some(j) = self.join.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            let _ = j.join();
        }
        let mut pc = self.pc.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match &self.mic {
            None => std::mem::take(&mut *pc),
            Some(mic) => {
                let mut mic = mic.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                // En fin de session, tout part : le plus court est complété.
                let n = pc.len().max(mic.len());
                pc.resize(n, 0.0);
                mic.resize(n, 0.0);
                mix_drain(&mut pc, &mut mic)
            }
        }
    }
}

/// Mixe et retire la partie commune de deux flux 16 kHz. Si l'un a plus de
/// `MAX_SKEW` d'avance (l'autre est muet : loopback sans son, micro coupé),
/// le retardataire est complété par du silence pour ne pas bloquer.
fn mix_drain(a: &mut Vec<f32>, b: &mut Vec<f32>) -> Vec<f32> {
    let (la, lb) = (a.len(), b.len());
    if la.abs_diff(lb) > MAX_SKEW {
        let n = la.max(lb) - MAX_SKEW / 2;
        if la < n { a.resize(n, 0.0); }
        if lb < n { b.resize(n, 0.0); }
    }
    let n = a.len().min(b.len());
    a.drain(..n)
        .zip(b.drain(..n))
        .map(|(x, y)| (x + y).clamp(-1.0, 1.0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_waits_for_small_skew() {
        let mut a = vec![0.1; 100];
        let mut b = vec![0.2; 60];
        let out = mix_drain(&mut a, &mut b);
        assert_eq!(out.len(), 60);
        assert!((out[0] - 0.3).abs() < 1e-6);
        assert_eq!(a.len(), 40); // l'avance reste en attente
        assert!(b.is_empty());
    }

    #[test]
    fn mix_pads_silent_stream_when_skew_is_large() {
        // Loopback muet : le micro ne doit pas rester bloqué.
        let mut pc = Vec::new();
        let mut mic = vec![0.5; MAX_SKEW + 4_000];
        let out = mix_drain(&mut pc, &mut mic);
        assert_eq!(out.len(), MAX_SKEW + 4_000 - MAX_SKEW / 2);
        assert!((out[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn mix_clamps() {
        let mut a = vec![0.9; 10];
        let mut b = vec![0.9; 10];
        assert!(mix_drain(&mut a, &mut b).iter().all(|s| *s <= 1.0));
    }

    #[test]
    fn source_parse() {
        let (both, pc) = if crate::platform::PC_SOUND {
            (SessionSource::Both, SessionSource::Pc)
        } else {
            (SessionSource::Mic, SessionSource::Mic)
        };
        assert_eq!(SessionSource::parse("both"), both);
        assert_eq!(SessionSource::parse("pc"), pc);
        assert_eq!(SessionSource::parse(""), pc);
    }
}
