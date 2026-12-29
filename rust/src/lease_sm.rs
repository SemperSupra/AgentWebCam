//! Pure, zero-I/O, idempotent lease state machine with monotonic fencing epochs.
//! Models exclusive camera ownership across human operators and concurrent automation actors.
#![allow(dead_code)]

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Actor {
    Human,
    Automation(String),
}

impl Actor {
    pub fn is_human(&self) -> bool {
        matches!(self, Actor::Human)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub request_id: String,
    pub actor: Actor,
    pub epoch: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Halted,
    AwaitingConsent(Holder),
    Active(Holder),
    Revoking(Holder),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Request { request_id: String, actor: Actor },
    Grant { request_id: String, epoch: u64 },
    Deny { request_id: String, epoch: u64 },
    Release { epoch: u64 },
    HumanPreempt,
    GlobalStop,
    Resume,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    IdempotentNoOp,
    PromptConsent { epoch: u64 },
    BeginCapture { epoch: u64 },
    CancelActive { epoch: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reject {
    Busy,
    Halted,
    StaleEpoch,
    InvalidTransition,
}

pub struct LeaseMachine {
    state: State,
    next_epoch: u64,
}

impl LeaseMachine {
    pub fn new() -> Self {
        Self {
            state: State::Idle,
            next_epoch: 1,
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn current_epoch(&self) -> Option<u64> {
        match &self.state {
            State::AwaitingConsent(h) | State::Active(h) | State::Revoking(h) => Some(h.epoch),
            State::Idle | State::Halted => None,
        }
    }

    fn alloc_epoch(&mut self) -> u64 {
        let e = self.next_epoch;
        self.next_epoch = self.next_epoch.saturating_add(1);
        e
    }

    pub fn apply(&mut self, event: Event) -> Result<Effect, Reject> {
        match event {
            Event::GlobalStop => match &self.state {
                State::Halted => Ok(Effect::IdempotentNoOp),
                State::Active(h) | State::AwaitingConsent(h) | State::Revoking(h) => {
                    let epoch = h.epoch;
                    self.state = State::Halted;
                    Ok(Effect::CancelActive { epoch })
                }
                State::Idle => {
                    self.state = State::Halted;
                    Ok(Effect::None)
                }
            },
            Event::Resume => match self.state {
                State::Halted => {
                    self.state = State::Idle;
                    Ok(Effect::None)
                }
                State::Idle => Ok(Effect::IdempotentNoOp),
                _ => Err(Reject::InvalidTransition),
            },
            Event::Request { request_id, actor } => match &self.state {
                State::Halted => {
                    if actor.is_human() {
                        self.state = State::Idle;
                        let epoch = self.alloc_epoch();
                        self.state = State::Active(Holder {
                            request_id,
                            actor,
                            epoch,
                        });
                        Ok(Effect::BeginCapture { epoch })
                    } else {
                        Err(Reject::Halted)
                    }
                }
                State::Idle => {
                    let epoch = self.alloc_epoch();
                    let is_human = actor.is_human();
                    let holder = Holder {
                        request_id,
                        actor,
                        epoch,
                    };
                    if is_human {
                        self.state = State::Active(holder);
                        Ok(Effect::BeginCapture { epoch })
                    } else {
                        self.state = State::AwaitingConsent(holder);
                        Ok(Effect::PromptConsent { epoch })
                    }
                }
                State::AwaitingConsent(h) | State::Active(h) => {
                    if h.request_id == request_id && h.actor == actor {
                        return Ok(Effect::IdempotentNoOp);
                    }
                    if actor.is_human() && !h.actor.is_human() {
                        let old_epoch = h.epoch;
                        self.state = State::Revoking(h.clone());
                        return Ok(Effect::CancelActive { epoch: old_epoch });
                    }
                    Err(Reject::Busy)
                }
                State::Revoking(h) => {
                    if h.request_id == request_id {
                        Ok(Effect::IdempotentNoOp)
                    } else {
                        Err(Reject::Busy)
                    }
                }
            },
            Event::Grant { request_id, epoch } => match &self.state {
                State::AwaitingConsent(h) => {
                    if h.epoch != epoch || h.request_id != request_id {
                        return Err(Reject::StaleEpoch);
                    }
                    self.state = State::Active(h.clone());
                    Ok(Effect::BeginCapture { epoch })
                }
                State::Active(h) if h.epoch == epoch && h.request_id == request_id => {
                    Ok(Effect::IdempotentNoOp)
                }
                _ => Err(Reject::StaleEpoch),
            },
            Event::Deny { request_id, epoch } => match &self.state {
                State::AwaitingConsent(h) if h.epoch == epoch && h.request_id == request_id => {
                    self.state = State::Idle;
                    Ok(Effect::None)
                }
                State::Idle => Ok(Effect::IdempotentNoOp),
                _ => Err(Reject::StaleEpoch),
            },
            Event::HumanPreempt => match &self.state {
                State::Idle | State::Halted => Ok(Effect::IdempotentNoOp),
                State::Revoking(_) => Ok(Effect::IdempotentNoOp),
                State::AwaitingConsent(h) | State::Active(h) => {
                    let epoch = h.epoch;
                    self.state = State::Revoking(h.clone());
                    Ok(Effect::CancelActive { epoch })
                }
            },
            Event::Release { epoch } => match &self.state {
                State::Idle | State::Halted => Ok(Effect::IdempotentNoOp),
                State::AwaitingConsent(h) | State::Active(h) | State::Revoking(h) => {
                    if h.epoch != epoch {
                        return Err(Reject::StaleEpoch);
                    }
                    self.state = State::Idle;
                    Ok(Effect::None)
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_and_idempotent_duplicate_request_and_release() {
        let mut sm = LeaseMachine::new();
        let req = Event::Request {
            request_id: "r1".into(),
            actor: Actor::Automation("codex".into()),
        };
        assert_eq!(sm.apply(req.clone()), Ok(Effect::PromptConsent { epoch: 1 }));
        assert_eq!(sm.apply(req), Ok(Effect::IdempotentNoOp));
        assert_eq!(
            sm.apply(Event::Grant {
                request_id: "r1".into(),
                epoch: 1
            }),
            Ok(Effect::BeginCapture { epoch: 1 })
        );
        // Duplicate grant is idempotent.
        assert_eq!(
            sm.apply(Event::Grant {
                request_id: "r1".into(),
                epoch: 1
            }),
            Ok(Effect::IdempotentNoOp)
        );
        assert_eq!(sm.apply(Event::Release { epoch: 1 }), Ok(Effect::None));
        // Duplicate release after Idle is idempotent.
        assert_eq!(
            sm.apply(Event::Release { epoch: 1 }),
            Ok(Effect::IdempotentNoOp)
        );
        assert_eq!(sm.state(), &State::Idle);
    }

    #[test]
    fn competing_automation_rejected_human_always_preempts() {
        let mut sm = LeaseMachine::new();
        assert_eq!(
            sm.apply(Event::Request {
                request_id: "a1".into(),
                actor: Actor::Automation("agent-a".into()),
            }),
            Ok(Effect::PromptConsent { epoch: 1 })
        );
        assert_eq!(
            sm.apply(Event::Grant {
                request_id: "a1".into(),
                epoch: 1
            }),
            Ok(Effect::BeginCapture { epoch: 1 })
        );
        // Second automation fails closed with Busy.
        assert_eq!(
            sm.apply(Event::Request {
                request_id: "b1".into(),
                actor: Actor::Automation("agent-b".into()),
            }),
            Err(Reject::Busy)
        );
        // Human preempts active automation.
        assert_eq!(
            sm.apply(Event::Request {
                request_id: "h1".into(),
                actor: Actor::Human,
            }),
            Ok(Effect::CancelActive { epoch: 1 })
        );
        assert!(matches!(sm.state(), State::Revoking(_)));
        // Old worker releases with epoch 1.
        assert_eq!(sm.apply(Event::Release { epoch: 1 }), Ok(Effect::None));
        // New human request proceeds immediately with epoch 2.
        assert_eq!(
            sm.apply(Event::Request {
                request_id: "h1".into(),
                actor: Actor::Human,
            }),
            Ok(Effect::BeginCapture { epoch: 2 })
        );
        // Stale epoch 1 release cannot clobber epoch 2.
        assert_eq!(sm.apply(Event::Release { epoch: 1 }), Err(Reject::StaleEpoch));
        assert_eq!(sm.current_epoch(), Some(2));
    }

    #[test]
    fn global_stop_halts_automation_and_human_can_override() {
        let mut sm = LeaseMachine::new();
        assert_eq!(sm.apply(Event::GlobalStop), Ok(Effect::None));
        assert_eq!(sm.apply(Event::GlobalStop), Ok(Effect::IdempotentNoOp));
        assert_eq!(
            sm.apply(Event::Request {
                request_id: "a1".into(),
                actor: Actor::Automation("agent-a".into()),
            }),
            Err(Reject::Halted)
        );
        assert_eq!(sm.apply(Event::Resume), Ok(Effect::None));
        assert_eq!(sm.apply(Event::Resume), Ok(Effect::IdempotentNoOp));
        assert_eq!(sm.state(), &State::Idle);
    }
}
