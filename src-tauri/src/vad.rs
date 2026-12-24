#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VadEvent { SpeechStarted, SpeechOngoing, SpeechEnded }

pub struct RingBuffer {
    data: Vec<f32>,
    capacity: usize,
}

impl RingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self { data: Vec::with_capacity(capacity), capacity }
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.data.extend_from_slice(samples);
        if self.data.len() > self.capacity {
            let excess = self.data.len() - self.capacity;
            self.data.drain(..excess);
        }
    }

    pub fn drain(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.data)
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn level(&self) -> f32 {
        if self.data.is_empty() {
            return 0.0;
        }
        (self.data.iter().map(|s| s * s).sum::<f32>() / self.data.len() as f32).sqrt()
    }
}

pub struct EnergyVad {
    threshold: f32,
    hangover_frames: u32,
    hangover_left: u32,
    in_speech: bool,
}

impl EnergyVad {
    /// `hangover_frames` = frames sans voix consécutives avant de déclarer la fin
    /// de parole (le moteur convertit silence_duration_ms → frames).
    pub fn new(threshold: f32, hangover_frames: u32) -> Self {
        Self {
            threshold,
            hangover_frames: hangover_frames.max(1),
            hangover_left: 0,
            in_speech: false,
        }
    }

    /// Seuil RMS configuré (lecture par le watcher du moteur).
    pub fn threshold(&self) -> f32 {
        self.threshold
    }

    pub fn push_frame(&mut self, rms: f32) -> VadEvent {
        if rms >= self.threshold {
            self.hangover_left = self.hangover_frames;
            if !self.in_speech {
                self.in_speech = true;
                return VadEvent::SpeechStarted;
            }
            VadEvent::SpeechOngoing
        } else if self.in_speech {
            if self.hangover_left > 1 {
                self.hangover_left -= 1;
                VadEvent::SpeechOngoing
            } else {
                self.in_speech = false;
                self.hangover_left = 0;
                VadEvent::SpeechEnded
            }
        } else {
            VadEvent::SpeechOngoing
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ringbuffer_drops_oldest_when_full() {
        let mut rb = RingBuffer::new(1000);
        let big: Vec<f32> = (0..1200).map(|i| i as f32).collect();
        rb.push(&big);
        assert_eq!(rb.len(), 1000);
        let out = rb.drain();
        assert_eq!(out.len(), 1000);
        assert!((out[0] - 200.0).abs() < 1e-4); // les 200 premiers ont été jetés
    }

    #[test]
    fn ringbuffer_level_is_rms() {
        let mut rb = RingBuffer::new(1000);
        let sine: Vec<f32> = (0..1000).map(|i| (i as f32 * 0.1).sin() * 0.5).collect();
        rb.push(&sine);
        assert!(rb.level() > 0.1 && rb.level() < 0.5);
    }

    #[test]
    fn vad_speech_cycle() {
        // threshold 0.01, hangover 2 frames
        let mut vad = EnergyVad::new(0.01, 2);
        let quiet_rms = 0.0f32;
        assert_eq!(vad.push_frame(quiet_rms), VadEvent::SpeechOngoing); // silence initial
        assert_eq!(vad.push_frame(0.05), VadEvent::SpeechStarted);
        assert_eq!(vad.push_frame(0.05), VadEvent::SpeechOngoing);
        assert_eq!(vad.push_frame(quiet_rms), VadEvent::SpeechOngoing); // hangover 1/2
        assert_eq!(vad.push_frame(quiet_rms), VadEvent::SpeechEnded);
    }

    #[test]
    fn vad_speech_reset_after_end() {
        let mut vad = EnergyVad::new(0.01, 1);
        assert_eq!(vad.push_frame(0.5), VadEvent::SpeechStarted);
        assert_eq!(vad.push_frame(0.001), VadEvent::SpeechEnded);
        // nouveau cycle possible après une fin de parole
        assert_eq!(vad.push_frame(0.5), VadEvent::SpeechStarted);
    }
}
