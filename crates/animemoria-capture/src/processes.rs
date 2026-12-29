use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub parent: u32,
    pub name: String,
}

pub fn owners_of(processes: &HashMap<u32, Process>, playing: &[u32]) -> HashSet<u32> {
    let mut owners = HashSet::new();
    for &process in playing {
        let mut current = process;
        while owners.insert(current) {
            let Some(parent) = same_program_parent(processes, current) else {
                break;
            };
            current = parent;
        }
    }
    owners
}

fn same_program_parent(processes: &HashMap<u32, Process>, child: u32) -> Option<u32> {
    let child = processes.get(&child)?;
    processes
        .get(&child.parent)
        .filter(|parent| parent.name.eq_ignore_ascii_case(&child.name))
        .map(|_| child.parent)
}
