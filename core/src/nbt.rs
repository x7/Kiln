use std::collections::HashMap;
use std::io::Read;

use anyhow::{Result, bail};

#[derive(Clone, Debug)]
pub enum Nbt {
    Num(f64),
    Str(String),
    List(Vec<Nbt>),
    Compound(HashMap<String, Nbt>),
    Array,
}

impl Nbt {
    pub fn get(&self, key: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(map) => map.get(key),
            _ => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Nbt::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn num(&self, key: &str) -> Option<f64> {
        match self.get(key)? {
            Nbt::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn list(&self, key: &str) -> &[Nbt] {
        match self.get(key) {
            Some(Nbt::List(items)) => items,
            _ => &[],
        }
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8]> {
        if self.pos + n > self.buf.len() {
            bail!("truncated NBT");
        }

        let out = &self.buf[self.pos..self.pos + n];
        self.pos += n;

        Ok(out)
    }

    fn be<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);

        Ok(out)
    }

    fn len(&mut self) -> Result<usize> {
        Ok(i32::from_be_bytes(self.be()?).max(0) as usize)
    }

    fn string(&mut self) -> Result<String> {
        let len = u16::from_be_bytes(self.be()?) as usize;

        Ok(java_utf8(self.take(len)?))
    }

    fn skip_array(&mut self, width: usize) -> Result<Nbt> {
        let len = self.len()?;
        self.take(len * width)?;

        Ok(Nbt::Array)
    }

    fn list(&mut self) -> Result<Nbt> {
        let tag = self.be::<1>()?[0];
        let len = self.len()?;
        let items = (0..len).map(|_| self.value(tag)).collect::<Result<Vec<_>>>()?;

        Ok(Nbt::List(items))
    }

    fn compound(&mut self) -> Result<Nbt> {
        let mut map = HashMap::new();
        loop {
            let tag = self.be::<1>()?[0];
            if tag == 0 {
                return Ok(Nbt::Compound(map));
            }

            let name = self.string()?;
            map.insert(name, self.value(tag)?);
        }
    }

    fn value(&mut self, tag: u8) -> Result<Nbt> {
        let v = match tag {
            1 => Nbt::Num(i8::from_be_bytes(self.be()?) as f64),
            2 => Nbt::Num(i16::from_be_bytes(self.be()?) as f64),
            3 => Nbt::Num(i32::from_be_bytes(self.be()?) as f64),
            4 => Nbt::Num(i64::from_be_bytes(self.be()?) as f64),
            5 => Nbt::Num(f32::from_be_bytes(self.be()?) as f64),
            6 => Nbt::Num(f64::from_be_bytes(self.be()?)),
            7 => self.skip_array(1)?,
            8 => Nbt::Str(self.string()?),
            9 => self.list()?,
            10 => self.compound()?,
            11 => self.skip_array(4)?,
            12 => self.skip_array(8)?,
            _ => bail!("bad NBT tag {tag}"),
        };

        Ok(v)
    }
}

fn java_utf8(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }

    let cont = |i: usize| bytes.get(i).filter(|b| *b & 0xc0 == 0x80).map(|b| (*b & 0x3f) as u32);
    let mut units = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i] as u32;
        let (code, used) = match b {
            0x00..=0x7f => (Some(b), 1),
            0xc0..=0xdf => (cont(i + 1).map(|c| (b & 0x1f) << 6 | c), 2),
            0xe0..=0xef => (cont(i + 1).zip(cont(i + 2)).map(|(c1, c2)| (b & 0x0f) << 12 | c1 << 6 | c2), 3),
            0xf0..=0xf7 => (
                cont(i + 1)
                    .zip(cont(i + 2))
                    .zip(cont(i + 3))
                    .map(|((c1, c2), c3)| (b & 0x07) << 18 | c1 << 12 | c2 << 6 | c3),
                4,
            ),
            _ => (None, 1),
        };

        match code {
            Some(c) if used == 4 && char::from_u32(c).is_some() => {
                let c = char::from_u32(c).unwrap_or_default();
                units.extend_from_slice(c.encode_utf16(&mut [0; 2]));
            }
            Some(c) if used < 4 => units.push(c as u16),
            _ => {
                units.push(0xfffd);
                i += 1;
                continue;
            }
        }

        i += used;
    }

    String::from_utf16_lossy(&units)
}

pub fn parse(bytes: &[u8]) -> Result<Nbt> {
    let raw = match bytes.starts_with(&[0x1f, 0x8b]) {
        true => gunzip(bytes)?,
        false => bytes.to_vec(),
    };

    let mut r = Reader { buf: &raw, pos: 0 };
    let tag = r.be::<1>()?[0];
    if tag != 10 {
        bail!("NBT root isn't a compound");
    }

    r.string()?;

    r.compound()
}

fn gunzip(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(bytes).read_to_end(&mut out)?;

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(name: &[u8]) -> Vec<u8> {
        let mut buf = vec![10, 0, 0, 8, 0, 9];
        buf.extend_from_slice(b"LevelName");
        buf.extend_from_slice(&(name.len() as u16).to_be_bytes());
        buf.extend_from_slice(name);
        buf.push(0);

        buf
    }

    fn name_of(raw: &[u8]) -> String {
        parse(&level(raw)).unwrap().str("LevelName").unwrap().to_string()
    }

    #[test]
    fn java_strings() {
        assert_eq!(name_of(b"Plain world"), "Plain world");
        assert_eq!(name_of("Café".as_bytes()), "Café");
        assert_eq!(name_of(b"Base \xed\xa0\xbc\xed\xbc\x8d"), "Base 🌍");
        assert_eq!(name_of(b"a\xc0\x80b"), "a\0b");
        assert_eq!(name_of("Base 🌍".as_bytes()), "Base 🌍");
        assert_eq!(name_of(b"bad \xff end"), "bad \u{fffd} end");
    }
}
