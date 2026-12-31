use std::time::Duration;

pub const DEFAULT_HOLD: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayState {
    Idle,
    Running { window: u64 },
    Holding { window: u64, since: Duration },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayEvent {
    Playing { window: u64 },
    Paused { window: u64, at: Duration },
    Closed { window: u64 },
    Tick { at: Duration },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayCommand {
    Start { window: u64 },
    Release { window: u64 },
}

#[derive(Debug)]
pub struct Replay {
    state: ReplayState,
    hold: Duration,
}

impl Replay {
    pub fn new(hold: Duration) -> Self {
        Self {
            state: ReplayState::Idle,
            hold,
        }
    }

    pub fn state(&self) -> ReplayState {
        self.state
    }

    pub fn window(&self) -> Option<u64> {
        match self.state {
            ReplayState::Idle => None,
            ReplayState::Running { window } | ReplayState::Holding { window, .. } => Some(window),
        }
    }

    pub fn handle(&mut self, event: ReplayEvent) -> Vec<ReplayCommand> {
        let held = self.window();
        match event {
            ReplayEvent::Playing { window } => {
                self.state = ReplayState::Running { window };
                if held == Some(window) {
                    return Vec::new();
                }
                held.map(|window| ReplayCommand::Release { window })
                    .into_iter()
                    .chain([ReplayCommand::Start { window }])
                    .collect()
            }
            ReplayEvent::Paused { window, at } => {
                if self.state == (ReplayState::Running { window }) {
                    self.state = ReplayState::Holding { window, since: at };
                }
                Vec::new()
            }
            ReplayEvent::Closed { window } => self.release_if(held == Some(window)),
            ReplayEvent::Tick { at } => {
                let expired = matches!(
                    self.state,
                    ReplayState::Holding { since, .. } if at.saturating_sub(since) >= self.hold
                );
                self.release_if(expired)
            }
        }
    }

    fn release_if(&mut self, release: bool) -> Vec<ReplayCommand> {
        let held = self.window().filter(|_| release);
        if held.is_some() {
            self.state = ReplayState::Idle;
        }
        held.map(|window| ReplayCommand::Release { window })
            .into_iter()
            .collect()
    }
}
