use std::fs::OpenOptions;
use std::path::PathBuf;

use memmap2::MmapMut;

const HEAD: usize = 32;
const SHRINK: u32 = 12;
const MAGIC: &[u8; 4] = b"KILN";

pub fn path_for(inst: &str, size: [u32; 2]) -> PathBuf {
    std::env::temp_dir().join(format!("kiln-scene-{inst}-{}x{}.bin", size[0], size[1]))
}

fn small(size: [u32; 2]) -> [u32; 2] {
    [(size[0] / SHRINK).max(1), (size[1] / SHRINK).max(1)]
}

#[derive(Default)]
pub struct Feed {
    path: PathBuf,
    map: Option<MmapMut>,
    seq: u32,
}

impl Feed {
    fn open(&mut self, path: PathBuf, size: [u32; 2]) -> std::io::Result<()> {
        if self.path == path && self.map.is_some() {
            return Ok(());
        }

        let [bw, bh] = small(size);
        let len = HEAD + (size[0] * size[1] * 4) as usize + (bw * bh * 4) as usize;
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path)?;
        if file.metadata()?.len() < len as u64 {
            file.set_len(len as u64)?;
        }

        let map = unsafe { MmapMut::map_mut(&file)? };
        let old = std::mem::replace(&mut self.path, path);
        self.map = Some(map);
        if !old.as_os_str().is_empty() && old != self.path {
            let _ = std::fs::remove_file(old);
        }

        Ok(())
    }

    pub fn write(&mut self, inst: &str, size: [u32; 2], px: &[u8]) -> std::io::Result<()> {
        self.open(path_for(inst, size), size)?;
        let [bw, bh] = small(size);
        let blur = blurred(px, size, [bw, bh]);
        let map = match self.map.as_mut() {
            Some(m) => m,
            None => return Ok(()),
        };

        self.seq = self.seq.wrapping_add(1) | 1;
        map[4..8].copy_from_slice(&self.seq.to_le_bytes());
        let body = HEAD + px.len();
        map[HEAD..body].copy_from_slice(px);
        map[body..body + blur.len()].copy_from_slice(&blur);
        for (i, v) in [size[0], size[1], bw, bh].iter().enumerate() {
            map[8 + i * 4..12 + i * 4].copy_from_slice(&v.to_le_bytes());
        }

        map[0..4].copy_from_slice(MAGIC);
        self.seq = self.seq.wrapping_add(1);
        map[4..8].copy_from_slice(&self.seq.to_le_bytes());

        Ok(())
    }

    pub fn close(&mut self) {
        self.map = None;
        if !self.path.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&self.path);
        }

        self.path = PathBuf::new();
    }
}

fn blurred(px: &[u8], size: [u32; 2], to: [u32; 2]) -> Vec<u8> {
    let [w, h] = size;
    let [bw, bh] = to;
    let mut out = vec![0u8; (bw * bh * 4) as usize];
    for by in 0..bh {
        for bx in 0..bw {
            let at = ((by * bw + bx) * 4) as usize;
            out[at..at + 4].copy_from_slice(&average(px, w, [bx * w / bw, by * h / bh, (bx + 1) * w / bw, (by + 1) * h / bh], 2));
        }
    }

    for _ in 0..2 {
        out = soften(&out, bw, bh);
    }

    out
}

fn average(px: &[u8], w: u32, r: [u32; 4], step: usize) -> [u8; 4] {
    let mut sum = [0u32; 4];
    let mut n = 0u32;
    for y in (r[1]..r[3]).step_by(step) {
        for x in (r[0]..r[2]).step_by(step) {
            let at = ((y * w + x) * 4) as usize;
            (0..4).for_each(|c| sum[c] += px[at + c] as u32);
            n += 1;
        }
    }

    sum.map(|v| (v / n.max(1)) as u8)
}

fn soften(src: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut out = vec![0u8; src.len()];
    for y in 0..h {
        for x in 0..w {
            let r = [x.saturating_sub(1), y.saturating_sub(1), (x + 2).min(w), (y + 2).min(h)];
            let at = ((y * w + x) * 4) as usize;
            out[at..at + 4].copy_from_slice(&average(src, w, r, 1));
        }
    }

    out
}
