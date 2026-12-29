use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;
use std::time::Duration;

use crate::{ClipInfo, FragmentRing};

#[derive(Debug, Clone)]
pub struct Clip {
    pub info: ClipInfo,
    pub bytes: Vec<u8>,
}

struct Collector(Rc<RefCell<Vec<Clip>>>);

impl Write for Collector {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(clip) = self.0.borrow_mut().last_mut() {
            clip.bytes.extend_from_slice(bytes);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn collector(clips: &Rc<RefCell<Vec<Clip>>>) -> impl FnMut(ClipInfo) -> io::Result<Collector> {
    let clips = clips.clone();
    move |info| {
        clips.borrow_mut().push(Clip {
            info,
            bytes: Vec::new(),
        });
        Ok(Collector(clips.clone()))
    }
}

pub(crate) fn range(ring: &FragmentRing, start: Duration, end: Duration) -> io::Result<Vec<Clip>> {
    let clips = Rc::default();
    ring.write_range(start, end, collector(&clips))?;
    Ok(clips.take())
}

pub(crate) fn tail(ring: &FragmentRing, length: Duration) -> io::Result<Vec<Clip>> {
    let clips = Rc::default();
    ring.write_tail(length, collector(&clips))?;
    Ok(clips.take())
}
