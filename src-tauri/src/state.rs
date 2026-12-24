use std::sync::Mutex;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SystemState { Idle, Recording, Transcribing, Paused, Error, Session }

impl SystemState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Recording => "Recording",
            Self::Transcribing => "Transcribing",
            Self::Paused => "Paused",
            Self::Error => "Error",
            Self::Session => "Session",
        }
    }
}

type Observer = Box<dyn Fn(SystemState) + Send + Sync>;

pub struct StateMachine {
    state: Mutex<SystemState>,
    entry_time: Mutex<Instant>,
    observer: Mutex<Option<Observer>>,
}

fn allowed(from: SystemState, to: SystemState) -> bool {
    use SystemState::*;
    match (from, to) {
        (Idle, Recording) | (Idle, Transcribing) | (Idle, Paused) => true,
        (Recording, Transcribing) | (Recording, Idle) | (Recording, Error) => true,
        (Transcribing, Idle) | (Transcribing, Error) => true,
        (Paused, Idle) | (Paused, Error) => true,
        (Error, Idle) => true,
        // Mode Session (son du PC) : exclusif avec la dictée.
        (Idle, Session) | (Session, Idle) => true,
        _ => false,
    }
}

impl StateMachine {
    pub fn new(initial: SystemState) -> Self {
        Self {
            state: Mutex::new(initial),
            entry_time: Mutex::new(Instant::now()),
            observer: Mutex::new(None),
        }
    }

    pub fn state(&self) -> SystemState {
        *self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn set_observer(&self, f: Observer) {
        *self.observer.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(f);
    }

    pub fn try_transition(&self, target: SystemState) -> bool {
        let mut st = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let accepted = allowed(*st, target);
        if accepted {
            log::debug!("FSM: {:?} -> {:?}", *st, target);
            *st = target;
            *self.entry_time.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Instant::now();
        } else {
            log::debug!("FSM: rejected {:?} -> {:?}", *st, target);
        }
        drop(st);
        if accepted {
            if let Some(f) = self.observer.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
                f(target);
            }
        }
        accepted
    }

    pub fn force_state(&self, target: SystemState, reason: &str) {
        let mut st = self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        log::warn!("FSM: force {:?} -> {:?} ({})", *st, target, reason);
        *st = target;
        *self.entry_time.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Instant::now();
        drop(st);
        if let Some(f) = self.observer.lock().unwrap_or_else(std::sync::PoisonError::into_inner).as_ref() {
            f(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn legal_transition_succeeds() {
        let fsm = StateMachine::new(SystemState::Idle);
        assert!(fsm.try_transition(SystemState::Recording));
        assert_eq!(fsm.state(), SystemState::Recording);
    }

    #[test]
    fn transcribing_to_recording_is_forbidden() {
        // Règle d'or héritée du v2 : jamais de transcription concurrente.
        let fsm = StateMachine::new(SystemState::Transcribing);
        assert!(!fsm.try_transition(SystemState::Recording));
    }

    #[test]
    fn force_state_bypasses_table() {
        let fsm = StateMachine::new(SystemState::Recording);
        fsm.force_state(SystemState::Idle, "test");
        assert_eq!(fsm.state(), SystemState::Idle);
    }

    #[test]
    fn observer_called_on_transition() {
        let fsm = StateMachine::new(SystemState::Idle);
        let hits = Arc::new(Mutex::new(Vec::new()));
        let h2 = hits.clone();
        fsm.set_observer(Box::new(move |s| h2.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(s)));
        fsm.try_transition(SystemState::Recording);
        assert_eq!(*hits.lock().unwrap_or_else(std::sync::PoisonError::into_inner), vec![SystemState::Recording]);
    }

    #[test]
    fn idle_to_transcribing_allowed() {
        let fsm = StateMachine::new(SystemState::Idle);
        assert!(fsm.try_transition(SystemState::Transcribing));
    }

    #[test]
    fn paused_to_recording_rejected() {
        let fsm = StateMachine::new(SystemState::Paused);
        assert!(!fsm.try_transition(SystemState::Recording));
    }
}
