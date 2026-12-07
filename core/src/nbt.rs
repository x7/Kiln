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

        Ok(String::from_utf8_lossy(self.take(len)?).into_owned())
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
