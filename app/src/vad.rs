#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VadEvent { SpeechStarted, SpeechOngoing, SpeechEnded }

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
