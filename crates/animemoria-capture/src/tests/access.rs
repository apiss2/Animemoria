use std::cell::Cell;

use crate::CaptureError;
use crate::access::ScreenAccess;

#[derive(Default)]
struct System {
    access: ScreenAccess,
    asked: Cell<u32>,
    queried: Cell<u32>,
}

impl System {
    fn look(&self, granted: bool, works: bool) -> Result<u32, CaptureError> {
        self.access.query(
            granted,
            || self.asked.set(self.asked.get() + 1),
            || {
                self.queried.set(self.queried.get() + 1);
                works.then_some(7).ok_or("refused by the system")
            },
        )
    }

    fn counts(&self) -> (u32, u32) {
        (self.asked.get(), self.queried.get())
    }
}

#[test]
fn without_permission_the_system_is_asked_once_and_never_queried() {
    let system = System::default();
    for _ in 0..5 {
        assert_eq!(
            system.look(false, true),
            Err(CaptureError::PermissionDenied)
        );
    }
    assert_eq!(system.counts(), (1, 0));
    assert_eq!(system.look(true, true), Ok(7));
    assert_eq!(
        system.look(false, true),
        Err(CaptureError::PermissionDenied)
    );
    assert_eq!(system.counts(), (1, 1));
}

#[test]
fn a_permission_that_does_not_work_is_not_queried_again_until_retried() {
    let system = System::default();
    for _ in 0..5 {
        assert_eq!(
            system.look(true, false),
            Err(CaptureError::PermissionDenied)
        );
    }
    assert_eq!(system.counts(), (0, 1));
    system.access.retry();
    assert_eq!(system.look(true, true), Ok(7));
    assert_eq!(system.look(true, true), Ok(7));
    assert_eq!(system.counts(), (0, 3));
}

#[test]
fn losing_the_permission_forgets_the_earlier_failure() {
    let system = System::default();
    assert_eq!(
        system.look(true, false),
        Err(CaptureError::PermissionDenied)
    );
    assert_eq!(
        system.look(false, true),
        Err(CaptureError::PermissionDenied)
    );
    assert_eq!(system.look(true, true), Ok(7));
    assert_eq!(system.counts(), (1, 2));
}
