//! Capture audio via cpal — pattern thread-owner.
//!
//! `cpal::Stream` n'est pas `Send` : il est créé, joué et détruit dans un
//! thread dédié qui ne reçoit qu'une commande `Stop`. Le buffer d'échantillons
//! est un `Arc<Mutex<..>>` partagé, lisible par le caller pendant la capture.

use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

pub fn downsample_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || samples.is_empty() {
        return samples.to_vec();
    }
    let ratio = from_rate as f32 / to_rate as f32;
    let out_len = (samples.len() as f32 / ratio) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = i as f32 * ratio;
        let idx = pos as usize;
        let frac = pos - idx as f32;
        let a = samples[idx];
        let b = samples.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

/// Rééchantillonneur linéaire AVEC ÉTAT : même interpolation que
/// `downsample_linear`, mais il continue d'un chunk au suivant sans saut de
/// phase. Indispensable pour le flux du micro, livré par petits morceaux.
#[derive(Debug)]
pub struct Downsampler {
    ratio: f64,
    /// Position du prochain échantillon à produire, relative à `tail`.
    pos: f64,
    /// Derniers échantillons reçus, gardés pour interpoler à la frontière du
    /// chunk suivant.
    tail: Vec<f32>,
    keep: usize,
}

impl Downsampler {
    pub fn new(from_rate: u32, to_rate: u32) -> Self {
        let ratio = from_rate as f64 / to_rate as f64;
        Self {
            ratio,
            pos: 0.0,
            tail: Vec::new(),
            keep: ratio.ceil().max(1.0) as usize,
        }
    }

    /// Pousse un chunk au taux d'entrée ; retourne les échantillons produits
    /// au taux de sortie (vide pour un chunk très court).
    pub fn push(&mut self, chunk: &[f32]) -> Vec<f32> {
        if self.ratio == 1.0 {
            return chunk.to_vec();
        }
        if chunk.is_empty() {
            return Vec::new();
        }
        let mut buf = Vec::with_capacity(self.tail.len() + chunk.len());
        buf.extend_from_slice(&self.tail);
        buf.extend_from_slice(chunk);
        let mut out = Vec::with_capacity((chunk.len() as f64 / self.ratio) as usize + 2);
        // Interpoler demande buf[i] et buf[i + 1] : on s'arrête avant la fin.
        let last = (buf.len() - 1) as f64;
        while self.pos < last {
            let idx = self.pos as usize;
            let frac = (self.pos - idx as f64) as f32;
            let a = buf[idx];
            let b = buf[idx + 1];
            out.push(a + (b - a) * frac);
            self.pos += self.ratio;
        }
        // En sortie de boucle, pos atteint la fin du buffer : seuls ses
        // derniers échantillons peuvent encore servir au chunk suivant.
        if buf.len() > self.keep {
            let start = buf.len() - self.keep;
            self.tail = buf[start..].to_vec();
            self.pos -= start as f64;
        } else {
            self.tail = buf;
        }
        out
    }
}

enum AudioCommand {
    Stop,
}

pub struct AudioCapture {
    cmd_tx: mpsc::Sender<AudioCommand>,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl AudioCapture {
    /// Démarre la capture du micro par défaut dans un thread dédié.
    /// Émet le RMS par frame via `on_level`.
    pub fn start(
        on_chunk: impl Fn(f32, &[f32]) + Send + 'static,
        device_name: Option<String>,
    ) -> Result<Self, String> {
        let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
        let samples_cb = samples.clone();

        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCommand>();
        let (rate_tx, rate_rx) = mpsc::channel::<Result<u32, String>>();

        let join = std::thread::Builder::new()
            .name("audio-capture".into())
            .spawn(move || {
                let host = cpal::default_host();
                let built = (|| -> Result<(cpal::Stream, u32), String> {
                    let device = match device_name.as_deref().filter(|s| !s.is_empty()) {
                        None => host
                            .default_input_device()
                            .ok_or_else(|| "Aucun micro détecté".to_string())?,
                        Some(name) => {
                            let found = host
                                .input_devices()
                                .map_err(|e| format!("Enum micros: {e}"))?
                                .find(|d| d.name().map(|n| n == name).unwrap_or(false));
                            found.ok_or_else(|| format!("Micro introuvable: {name}"))?
                        }
                    };
                    let cfg = device
                        .default_input_config()
                        .map_err(|e| format!("Config micro indisponible: {}", e))?;
                    let rate = cfg.sample_rate().0;
                    let channels = cfg.channels() as usize;
                    // Les chunks du callback partent à 16 kHz : le streaming
                    // natif et la prévisualisation les donnent tels quels au
                    // modèle. Seul `stop()` rééchantillonnait — un micro à
                    // 48 kHz fournissait de la parole ralentie ×3 (texte vide).
                    let mut to16k = Downsampler::new(rate, 16000);

                    let stream = device
                        .build_input_stream(
                            &cfg.clone().into(),
                            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                                let frames = data.len() / channels.max(1);
                                let mut mono = Vec::with_capacity(frames);
                                for f in 0..frames {
                                    let mut sum = 0.0f32;
                                    for c in 0..channels {
                                        sum += data[f * channels + c];
                                    }
                                    mono.push(sum / channels.max(1) as f32);
                                }
                                let rms = (mono.iter().map(|s| s * s).sum::<f32>()
                                    / mono.len().max(1) as f32)
                                    .sqrt();
                                let chunk16 = to16k.push(&mono);
                                on_chunk(rms, &chunk16);
                                samples_cb.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend_from_slice(&mono);
                            },
                            |e| eprintln!("audio stream error: {e}"),
                            None,
                        )
                        .map_err(|e| format!("Ouverture du flux impossible: {}", e))?;
                    stream
                        .play()
                        .map_err(|e| format!("Démarrage du flux impossible: {}", e))?;
                    Ok((stream, rate))
                })();

                let (stream, rate) = match built {
                    Ok(v) => {
                        let _ = rate_tx.send(Ok(v.1));
                        v
                    }
                    Err(e) => {
                        let _ = rate_tx.send(Err(e));
                        return;
                    }
                };

                // Le stream vit uniquement dans ce thread.
                match cmd_rx.recv() {
                    Ok(AudioCommand::Stop) | Err(_) => drop(stream),
                }
            })
            .map_err(|e| format!("Thread capture: {e}"))?;

        let rate = rate_rx
            .recv()
            .map_err(|e| format!("Thread capture interrompu: {e}"))?
            ?;

        Ok(Self {
            cmd_tx,
            samples,
            rate,
            join: Mutex::new(Some(join)),
        })
    }

    /// Arrête la capture et retourne les échantillons mono resamplés à 16 kHz.
    pub fn stop(self) -> Vec<f32> {
        let _ = self.cmd_tx.send(AudioCommand::Stop);
        if let Some(j) = self.join.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take() {
            let _ = j.join();
        }
        let raw = self.samples.lock().unwrap_or_else(std::sync::PoisonError::into_inner).drain(..).collect::<Vec<f32>>();
        downsample_linear(&raw, self.rate, 16000)
    }
}

/// Encode un signal mono en WAV PCM 16 bits (outils de diagnostic).
pub fn pcm16_wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let byte_len = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + byte_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + byte_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes()); // octets par seconde
    wav.extend_from_slice(&2u16.to_le_bytes()); // alignement
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits par échantillon
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&byte_len.to_le_bytes());
    for s in samples {
        let pcm = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsample_48k_to_16k_keeps_length_ratio() {
        let input: Vec<f32> = (0..4800).map(|i| i as f32).collect();
        let out = downsample_linear(&input, 48000, 16000);
        assert_eq!(out.len(), 1600);
    }

    #[test]
    fn downsample_preserves_amplitude_range() {
        let input: Vec<f32> = (0..48000).map(|i| ((i as f32) / 100.0).sin()).collect();
        let out = downsample_linear(&input, 48000, 16000);
        let max = out.iter().cloned().fold(f32::MIN, f32::max);
        assert!(max <= 1.0 && max > 0.9);
    }

    #[test]
    fn downsample_same_rate_is_noop() {
        let input: Vec<f32> = vec![0.5; 1000];
        let out = downsample_linear(&input, 16000, 16000);
        assert_eq!(out.len(), 1000);
    }

    /// Le rééchantillonnage par chunks doit être identique à celui du buffer
    /// entier : aucune discontinuité aux frontières, quelle que soit la taille
    /// des chunks (le callback cpal ne garantit pas une taille fixe).
    #[test]
    fn downsampler_by_chunks_matches_whole_buffer() {
        for &(rate, chunk) in &[(48000u32, 480usize), (48000, 173), (44100, 441), (44100, 97), (32000, 640)] {
            let n = rate as usize / 2; // une demi-seconde de 440 Hz
            let signal: Vec<f32> = (0..n)
                .map(|i| ((i as f32) * 440.0 * std::f32::consts::TAU / rate as f32).sin())
                .collect();
            let reference = downsample_linear(&signal, rate, 16000);
            let mut ds = Downsampler::new(rate, 16000);
            let mut got = Vec::new();
            for piece in signal.chunks(chunk) {
                got.extend(ds.push(piece));
            }
            assert!(
                (got.len() as i64 - reference.len() as i64).abs() <= 1,
                "{rate} Hz par {chunk} : {} échantillons contre {}",
                got.len(),
                reference.len()
            );
            for (i, (a, b)) in got.iter().zip(&reference).enumerate() {
                assert!((a - b).abs() < 2e-3, "{rate} Hz par {chunk}, échantillon {i} : {a} contre {b}");
            }
        }
    }

    #[test]
    fn downsampler_accepts_chunks_shorter_than_the_ratio() {
        let mut ds = Downsampler::new(48000, 16000); // garde 3 échantillons
        let signal: Vec<f32> = (0..900).map(|i| (i as f32 / 7.0).sin()).collect();
        let mut got = Vec::new();
        for piece in signal.chunks(2) {
            got.extend(ds.push(piece));
        }
        let reference = downsample_linear(&signal, 48000, 16000);
        assert!((got.len() as i64 - reference.len() as i64).abs() <= 1);
        for (a, b) in got.iter().zip(&reference) {
            assert!((a - b).abs() < 2e-3, "{a} contre {b}");
        }
        assert!(ds.push(&[]).is_empty());
    }

    /// Le WAV de diagnostic doit être du PCM 16 bits lisible (une première
    /// version y écrivait des flottants bruts : le fichier était illisible).
    #[test]
    fn pcm16_wav_is_readable_with_matching_samples() {
        let samples = vec![0.0f32, 0.5, -0.5, 1.0, -1.0, 0.25];
        let bytes = pcm16_wav(&samples, 16000);
        let mut reader = hound::WavReader::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(reader.spec().sample_rate, 16000);
        assert_eq!(reader.spec().channels, 1);
        let decoded: Vec<i16> = reader.samples::<i16>().map(|s| s.unwrap()).collect();
        assert_eq!(decoded, vec![0, 16383, -16383, 32767, -32767, 8191]);
    }

    /// Régression : les chunks livrés par le callback DOIVENT être à 16 kHz.
    /// Le streaming natif et la prévisualisation les consomment tels quels ;
    /// seuls le chemin batch (`stop()`) rééchantillonnait. Un micro à 48 kHz
    /// donnait au modèle de la parole ralentie ×3 → texte vide.
    /// Skippé sans micro (CI).
    #[test]
    fn capture_callback_chunks_are_16k() {
        use std::sync::atomic::Ordering;
        let total = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let total_cb = Arc::clone(&total);
        let capture =
            match AudioCapture::start(move |_, chunk| { total_cb.fetch_add(chunk.len(), Ordering::Relaxed); }, None) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("pas de micro ({e}) — skippé");
                    return;
                }
            };
        let start = std::time::Instant::now();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let elapsed = start.elapsed().as_secs_f64();
        drop(capture);
        let n = total.load(Ordering::Relaxed);
        let rate = n as f64 / elapsed;
        eprintln!("callback: {n} échantillons en {elapsed:.2} s = {rate:.0} échantillons/s");
        assert!(
            (15000.0..=17000.0).contains(&rate),
            "le callback doit livrer du 16 kHz, reçu {rate:.0} échantillons/s"
        );
    }
}

/// Décode n'importe quel fichier audio (mp3, m4a, ogg, flac, wav — symphonia)
/// vers mono f32 16 kHz, prêt pour whisper/Nemotron.
pub fn decode_file_to_16k(path: &std::path::Path) -> Result<Vec<f32>, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let src = std::fs::File::open(path).map_err(|e| format!("Fichier: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(src), Default::default());
    let hint = Hint::new();
    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| format!("Format audio non reconnu: {e}"))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != symphonia::core::codecs::CODEC_TYPE_NULL)
        .ok_or_else(|| "Aucune piste audio".to_string())?
        .clone();
    let track_id = track.id;
    let src_rate = track.codec_params.sample_rate.unwrap_or(44100) as u32;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("Décodeur: {e}"))?;

    let mut mono: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(ref e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break
            }
            Err(_) => break,
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = *decoded.spec();
                let cap = decoded.capacity() as u64;
                let mut sbuf = SampleBuffer::<f32>::new(cap, spec);
                sbuf.copy_interleaved_ref(decoded);
                // moyenne des canaux -> mono
                let ch = spec.channels.count().max(1);
                let frames = sbuf.samples().len() / ch;
                for f in 0..frames {
                    let mut sum = 0.0f32;
                    for c in 0..ch {
                        sum += sbuf.samples()[f * ch + c];
                    }
                    mono.push(sum / ch as f32);
                }
            }
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    let _ = src_rate;
    let out_rate = track.codec_params.sample_rate.unwrap_or(44100);
    Ok(downsample_linear(&mono, out_rate, 16000))
}
