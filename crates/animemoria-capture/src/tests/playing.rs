use std::collections::HashSet;
use std::time::Duration;

use crate::playing::{RecentPids, application_processes, audio_output_pids};
use crate::processes::owners_of;

const ASSERTIONS: &str = r#"
Listed by owning process:
   pid 793(coreaudiod): [0x01] 00:00:02 PreventUserIdleSystemSleep named: "com.apple.audio.out"
\tCreated for PID: 301.
\tResources: audio-out BuiltInSpeakerDevice
   pid 793(coreaudiod): [0x02] 00:00:09 PreventUserIdleSystemSleep named: "com.apple.audio.in"
\tCreated for PID: 555.
\tResources: audio-in BuiltInMicrophoneDevice
   pid 618(WindowServer): [0x03] 00:00:06 UserIsActive named: "tickle"
\tCreated for PID: 777.
\tResources: audio-out BuiltInSpeakerDevice
   pid 793(coreaudiod): [0x04] 00:00:01 PreventUserIdleSystemSleep named: "broken"
\tResources: audio-out BuiltInSpeakerDevice
"#;

const PROCESSES: &str = "
    1     0 /sbin/launchd
  100     1 /Applications/Google Chrome.app/Contents/MacOS/Google Chrome
  301   100 /Applications/Google Chrome.app/Contents/Frameworks/Helper.app/Contents/MacOS/Helper
  400     1 /Applications/Terminal.app/Contents/MacOS/Terminal
  401   400 /opt/homebrew/bin/ffplay
not a process
";

#[test]
fn only_processes_playing_through_an_output_count() {
    assert_eq!(audio_output_pids(ASSERTIONS), [301]);
    assert!(audio_output_pids("").is_empty());
}

#[test]
fn a_helper_marks_the_application_that_owns_it() {
    let processes = application_processes(PROCESSES);
    assert_eq!(processes.len(), 5);
    let owners = owners_of(&processes, &[301]);
    assert!(owners.contains(&100) && owners.contains(&301));
    assert!(!owners.contains(&1));
}

#[test]
fn a_program_does_not_mark_the_terminal_that_started_it() {
    let owners = owners_of(&application_processes(PROCESSES), &[401]);
    assert!(owners.contains(&401) && !owners.contains(&400));
}

fn read(recent: &mut RecentPids, millis: u64, answer: Result<u32, ()>) -> Result<HashSet<u32>, ()> {
    recent.at(Duration::from_millis(millis), || {
        answer.map(|pid| HashSet::from([pid]))
    })
}

#[test]
fn keeps_an_answer_until_its_lifetime_has_passed() {
    let mut recent = RecentPids::new(Duration::from_millis(2500));
    assert_eq!(read(&mut recent, 1000, Ok(1)), Ok(HashSet::from([1])));
    assert_eq!(read(&mut recent, 3499, Ok(2)), Ok(HashSet::from([1])));
    assert_eq!(read(&mut recent, 3500, Ok(2)), Ok(HashSet::from([2])));
    assert_eq!(read(&mut recent, 4000, Ok(3)), Ok(HashSet::from([2])));
}

#[test]
fn reads_again_after_a_failure_instead_of_keeping_it() {
    let mut recent = RecentPids::new(Duration::from_millis(2500));
    assert_eq!(read(&mut recent, 0, Err(())), Err(()));
    assert_eq!(read(&mut recent, 1, Ok(1)), Ok(HashSet::from([1])));
    assert_eq!(read(&mut recent, 2501, Err(())), Err(()));
    assert_eq!(read(&mut recent, 2502, Ok(2)), Ok(HashSet::from([2])));
}
