use std::collections::{HashMap, HashSet};
use std::thread;

use wasapi::{Device, DeviceCollection, DeviceEnumerator, Direction, SessionState};
use winsafe as w;

use super::{keep_multithreaded_apartment, platform};
use crate::{CaptureError, Process, owners_of};

pub fn audible_processes() -> Result<HashSet<u32>, CaptureError> {
    let playing = thread::spawn(playing_processes)
        .join()
        .map_err(|_| platform("audio session thread panicked"))??;
    Ok(owners_of(&processes()?, &playing))
}

fn playing_processes() -> Result<Vec<u32>, CaptureError> {
    keep_multithreaded_apartment()?;
    active_sessions(&render_devices()?)
}

fn active_sessions(devices: &DeviceCollection) -> Result<Vec<u32>, CaptureError> {
    let mut playing = Vec::new();
    for device in devices {
        add_active(&device.map_err(platform)?, &mut playing)?;
    }
    Ok(playing)
}

fn render_devices() -> Result<DeviceCollection, CaptureError> {
    DeviceEnumerator::new()
        .and_then(|enumerator| enumerator.get_device_collection(Direction::Render))
        .map_err(platform)
}

fn add_active(device: &Device, playing: &mut Vec<u32>) -> Result<(), CaptureError> {
    let sessions = device
        .get_iaudiosessionmanager()
        .and_then(|manager| manager.get_audiosessionenumerator())
        .map_err(platform)?;
    for session in &sessions {
        let session = session.map_err(platform)?;
        if matches!(session.get_state(), Ok(SessionState::Active)) {
            playing.extend(session.get_process_id().ok());
        }
    }
    Ok(())
}

fn processes() -> Result<HashMap<u32, Process>, CaptureError> {
    let mut snapshot = w::HPROCESSLIST::CreateToolhelp32Snapshot(w::co::TH32CS::SNAPPROCESS, None)
        .map_err(platform)?;
    let mut found = HashMap::new();
    for entry in snapshot.iter_processes() {
        let entry = entry.map_err(platform)?;
        let process = Process {
            parent: entry.th32ParentProcessID,
            name: entry.szExeFile(),
        };
        found.insert(entry.th32ProcessID, process);
    }
    Ok(found)
}
