#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    pub size: (u32, u32),
    pub rgba: Vec<u8>,
}

impl Level {
    fn halved(rgba: &[u8], (width, height): (u32, u32)) -> Self {
        let size = ((width / 2).max(1), (height / 2).max(1));
        let at = |x: u32, y: u32| {
            let (x, y) = (x.min(width - 1) as usize, y.min(height - 1) as usize);
            (y * width as usize + x) * 4
        };
        let mut halved = Vec::with_capacity(size.0 as usize * size.1 as usize * 4);
        for y in 0..size.1 {
            for x in 0..size.0 {
                let (left, top) = (x * 2, y * 2);
                let corners = [
                    at(left, top),
                    at(left + 1, top),
                    at(left, top + 1),
                    at(left + 1, top + 1),
                ];
                halved.extend((0..4).map(|channel| {
                    let total: u16 = corners.map(|c| u16::from(rgba[c + channel])).iter().sum();
                    ((total + 2) / 4) as u8
                }));
            }
        }
        Self { size, rgba: halved }
    }

    pub fn below(rgba: &[u8], size: (u32, u32)) -> Vec<Self> {
        let count = size.0.max(size.1).max(1).ilog2() as usize;
        let mut levels: Vec<Self> = Vec::with_capacity(count);
        for _ in 0..count {
            let next = match levels.last() {
                Some(last) => Self::halved(&last.rgba, last.size),
                None => Self::halved(rgba, size),
            };
            levels.push(next);
        }
        levels
    }
}
