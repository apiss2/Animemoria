use std::collections::HashMap;

use crate::Process;

const BUNDLE: &str = ".app/";

pub fn audio_output_pids(assertions: &str) -> Vec<u32> {
    assertions
        .split("pid ")
        .filter(|entry| entry.contains("(coreaudiod)") && entry.contains("Resources: audio-out"))
        .filter_map(created_for)
        .collect()
}

fn created_for(entry: &str) -> Option<u32> {
    let (_, rest) = entry.split_once("Created for PID: ")?;
    rest.split('.').next()?.trim().parse().ok()
}

pub fn application_processes(listing: &str) -> HashMap<u32, Process> {
    listing.lines().filter_map(application_process).collect()
}

fn application_process(line: &str) -> Option<(u32, Process)> {
    let (id, rest) = line.trim_start().split_once(' ')?;
    let (parent, command) = rest.trim_start().split_once(' ')?;
    let command = command.trim();
    let name = command
        .find(BUNDLE)
        .map_or(command, |at| &command[..at + BUNDLE.len()]);
    let process = Process {
        parent: parent.parse().ok()?,
        name: name.to_owned(),
    };
    Some((id.parse().ok()?, process))
}
