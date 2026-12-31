use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::processes::Process;

pub struct RecentPids {
    lifetime: Duration,
    held: Option<(Duration, HashSet<u32>)>,
}

impl RecentPids {
    pub fn new(lifetime: Duration) -> Self {
        Self {
            lifetime,
            held: None,
        }
    }

    pub fn at<E>(
        &mut self,
        now: Duration,
        read: impl FnOnce() -> Result<HashSet<u32>, E>,
    ) -> Result<HashSet<u32>, E> {
        if let Some((taken, pids)) = &self.held
            && now.saturating_sub(*taken) < self.lifetime
        {
            return Ok(pids.clone());
        }
        let pids = read()?;
        self.held = Some((now, pids.clone()));
        Ok(pids)
    }
}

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
    const BUNDLE: &str = ".app/";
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
