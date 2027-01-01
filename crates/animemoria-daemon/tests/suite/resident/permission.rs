use super::*;

const NEEDED: &str = "画面収録の許可が必要";

impl Rig {
    fn deny(&mut self, denied: bool) {
        self.fake.world.lock().unwrap().denied = denied;
    }

    fn status(&self) -> String {
        self.seen().statuses.last().cloned().unwrap()
    }

    fn notices(&self) -> usize {
        self.seen().notices.len()
    }

    fn problem(&mut self) -> Option<String> {
        match self.ask(Message::GetState) {
            Message::State(state) => state.problem,
            other => panic!("{other:?}"),
        }
    }

    fn retries(&self) -> u32 {
        self.fake.world.lock().unwrap().retries
    }
}

#[test]
fn a_missing_permission_is_announced_once_and_waited_out_quietly() {
    let mut rig = Rig::new(anime(true));
    rig.deny(true);
    for second in 1..=30 {
        rig.at(second * 1000);
    }
    assert_eq!(rig.notices(), 1);
    assert_eq!(rig.status(), NEEDED);
    assert!(
        rig.problem()
            .unwrap()
            .contains("画面収録の許可がありません")
    );
    assert_eq!(rig.retries(), 0);
}

#[test]
fn doing_something_by_hand_tries_again_and_says_so_again() {
    let mut rig = Rig::new(anime(true));
    rig.deny(true);
    rig.at(1000);
    rig.press(Action::Screenshot);
    rig.press(Action::SaveReplay);
    rig.choose(TrayItem::Record);
    rig.at(2000);
    assert_eq!(rig.notices(), 4);
    assert_eq!(rig.retries(), 3);
    assert_eq!(rig.status(), NEEDED);
}

#[test]
fn a_granted_permission_brings_the_resident_back_without_a_restart() {
    let mut rig = Rig::new(anime(true));
    rig.deny(true);
    rig.at(1000);
    rig.deny(false);
    rig.at(2000);
    assert_ne!(rig.status(), NEEDED);
    assert_eq!(rig.problem(), None);
    assert!(rig.capturing());
    rig.deny(true);
    rig.at(3000);
    rig.at(4000);
    assert_eq!(rig.notices(), 2);
}
