use animemoria_capture::{application_processes, audio_output_pids, owners_of};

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
