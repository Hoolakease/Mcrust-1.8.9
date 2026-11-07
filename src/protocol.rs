//! Protocol 47 primitives, ported against the supplied PacketBuffer and codecs.
use aes::{
    cipher::{BlockEncrypt, KeyInit},
    Aes128,
};
use anyhow::{bail, ensure, Context, Result};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use std::io::{Read, Write};

pub const VERSION: i32 = 47;
pub const MAX_PACKET: usize = 2_097_151;
pub const MAX_INFLATED: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub id: i16,
    pub count: u8,
    pub damage: u16,
    pub nbt: Vec<u8>,
}
impl Slot {
    pub fn read(r: &mut Reader<'_>) -> Result<Option<Self>> {
        let id = r.i16()?;
        if id < 0 {
            return Ok(None);
        }
        Ok(Some(Self {
            id,
            count: r.u8()?,
            damage: r.u16()?,
            nbt: r.nbt()?.to_vec(),
        }))
    }
    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.id.to_be_bytes());
        out.push(self.count);
        out.extend(self.damage.to_be_bytes());
        out.extend_from_slice(&self.nbt);
    }
}

pub fn varint(mut n: i32, out: &mut Vec<u8>) {
    loop {
        let mut b = (n & 127) as u8;
        n = ((n as u32) >> 7) as i32;
        if n != 0 {
            b |= 128;
        }
        out.push(b);
        if n == 0 {
            break;
        }
    }
}

pub fn string(s: &str, out: &mut Vec<u8>) {
    varint(s.len() as i32, out);
    out.extend_from_slice(s.as_bytes());
}

pub fn bytes(b: &[u8], out: &mut Vec<u8>) {
    varint(b.len() as i32, out);
    out.extend_from_slice(b);
}

pub struct Reader<'a> {
    data: &'a [u8],
    pub pos: usize,
}
impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(n <= self.remaining(), "truncated packet");
        let b = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(b)
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into()?))
    }
    pub fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }
    pub fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into()?))
    }
    pub fn i64(&mut self) -> Result<i64> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into()?))
    }
    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.i32()? as u32))
    }
    pub fn f64(&mut self) -> Result<f64> {
        Ok(f64::from_bits(self.i64()? as u64))
    }
    pub fn varint(&mut self) -> Result<i32> {
        let mut n = 0u32;
        for i in 0..5 {
            let b = self.u8()?;
            ensure!(i != 4 || b & 0xf0 == 0, "VarInt overflows 32 bits");
            n |= ((b & 127) as u32) << (7 * i);
            if b & 128 == 0 {
                return Ok(n as i32);
            }
        }
        bail!("VarInt exceeds five bytes")
    }
    pub fn count(&mut self, max: usize) -> Result<usize> {
        let n = self.varint()?;
        ensure!(n >= 0 && n as usize <= max, "invalid length {n}");
        Ok(n as usize)
    }
    pub fn bytes(&mut self, max: usize) -> Result<&'a [u8]> {
        let n = self.count(max)?;
        self.take(n)
    }
    pub fn string(&mut self, max: usize) -> Result<String> {
        let s = std::str::from_utf8(self.bytes(max * 4)?)?;
        ensure!(
            s.encode_utf16().count() <= max,
            "string exceeds character limit"
        );
        Ok(s.to_owned())
    }
    pub fn position(&mut self) -> Result<[i32; 3]> {
        let n = self.i64()?;
        Ok([
            (n >> 38) as i32,
            (n << 26 >> 52) as i32,
            (n << 38 >> 38) as i32,
        ])
    }
    pub fn nbt(&mut self) -> Result<&'a [u8]> {
        let start = self.pos;
        let tag = self.u8()?;
        if tag != 0 {
            let n = self.u16()? as usize;
            self.take(n)?;
            self.nbt_payload(tag, 0)?;
        }
        Ok(&self.data[start..self.pos])
    }
    fn nbt_payload(&mut self, tag: u8, depth: usize) -> Result<()> {
        ensure!(depth < 32, "NBT nesting exceeds limit");
        match tag {
            1 => {
                self.take(1)?;
            }
            2 => {
                self.take(2)?;
            }
            3 | 5 => {
                self.take(4)?;
            }
            4 | 6 => {
                self.take(8)?;
            }
            7 | 11 | 12 => {
                let count = self.i32()?;
                ensure!(
                    count >= 0 && count as usize <= MAX_INFLATED,
                    "invalid NBT array length"
                );
                let size = match tag {
                    7 => 1,
                    11 => 4,
                    _ => 8,
                };
                self.take(count as usize * size)?;
            }
            8 => {
                let n = self.u16()? as usize;
                self.take(n)?;
            }
            9 => {
                let element = self.u8()?;
                let count = self.i32()?;
                ensure!(
                    count >= 0 && count as usize <= MAX_INFLATED,
                    "invalid NBT list length"
                );
                ensure!(element != 0 || count == 0, "invalid NBT end list");
                for _ in 0..count {
                    self.nbt_payload(element, depth + 1)?;
                }
            }
            10 => loop {
                let child = self.u8()?;
                if child == 0 {
                    break;
                }
                let n = self.u16()? as usize;
                self.take(n)?;
                self.nbt_payload(child, depth + 1)?;
            },
            _ => bail!("invalid NBT tag {tag}"),
        }
        Ok(())
    }
}

pub fn position(p: [i32; 3], out: &mut Vec<u8>) {
    let n = ((p[0] as i64 & 0x3ff_ffff) << 38)
        | ((p[1] as i64 & 4095) << 26)
        | (p[2] as i64 & 0x3ff_ffff);
    out.extend_from_slice(&n.to_be_bytes());
}

pub fn handshake(host: &str, port: u16, state: i32) -> Vec<u8> {
    let mut p = vec![0];
    varint(VERSION, &mut p);
    string(host, &mut p);
    p.extend_from_slice(&port.to_be_bytes());
    varint(state, &mut p);
    p
}

pub fn frame(packet: &[u8], threshold: Option<usize>) -> Result<Vec<u8>> {
    ensure!(packet.len() <= MAX_INFLATED, "packet too large");
    let mut body = Vec::new();
    if let Some(t) = threshold {
        if packet.len() >= t {
            varint(packet.len() as i32, &mut body);
            let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
            z.write_all(packet)?;
            body.extend(z.finish()?);
        } else {
            body.push(0);
            body.extend_from_slice(packet);
        }
    } else {
        body.extend_from_slice(packet);
    }
    ensure!(body.len() <= MAX_PACKET, "frame too large");
    let mut out = Vec::new();
    varint(body.len() as i32, &mut out);
    out.extend(body);
    Ok(out)
}

pub fn inflate(body: &[u8], threshold: Option<usize>) -> Result<Vec<u8>> {
    let Some(t) = threshold else {
        return Ok(body.to_vec());
    };
    let mut r = Reader::new(body);
    let n = r.count(MAX_INFLATED)?;
    let data = r.take(r.remaining())?;
    if n == 0 {
        ensure!(data.len() < t, "uncompressed packet exceeds threshold");
        return Ok(data.to_vec());
    }
    ensure!(n >= t, "compressed packet below threshold");
    let mut z = ZlibDecoder::new(data);
    let mut out = Vec::with_capacity(n);
    z.by_ref()
        .take((n + 1) as u64)
        .read_to_end(&mut out)
        .context("invalid zlib data")?;
    ensure!(
        out.len() == n && z.total_in() as usize == data.len(),
        "zlib size mismatch"
    );
    Ok(out)
}

/// Incremental framing retains partial length prefixes and bodies across TCP reads.
#[derive(Default)]
pub struct Framer {
    data: Vec<u8>,
    consumed: usize,
}
impl Framer {
    pub fn push(&mut self, b: &[u8]) -> Result<()> {
        if self.consumed != 0 {
            self.data.drain(..self.consumed);
            self.consumed = 0;
        }
        ensure!(
            self.data.len() + b.len() <= MAX_PACKET + 65536,
            "receive buffer overflow"
        );
        self.data.extend_from_slice(b);
        Ok(())
    }
    pub fn next_frame(&mut self) -> Result<Option<Vec<u8>>> {
        let data = &self.data[self.consumed..];
        let mut n = 0usize;
        for i in 0..3 {
            let Some(&b) = data.get(i) else {
                return Ok(None);
            };
            n |= ((b & 127) as usize) << (7 * i);
            if b & 128 == 0 {
                ensure!(n != 0 && n <= MAX_PACKET, "invalid frame size");
                if data.len() < i + 1 + n {
                    return Ok(None);
                }
                let out = data[i + 1..i + 1 + n].to_vec();
                self.consumed += i + 1 + n;
                return Ok(Some(out));
            }
        }
        bail!("frame length exceeds three bytes")
    }
}

/// AES/CFB8, continuous stream with IV equal to the shared secret (CryptManager).
pub struct Cfb8 {
    cipher: Aes128,
    state: [u8; 16],
}
impl Cfb8 {
    pub fn new(key: [u8; 16]) -> Self {
        Self {
            cipher: Aes128::new(&key.into()),
            state: key,
        }
    }
    pub fn apply(&mut self, data: &mut [u8], decrypt: bool) {
        for byte in data {
            let mut block = self.state.into();
            self.cipher.encrypt_block(&mut block);
            let input = *byte;
            *byte ^= block[0];
            self.state.copy_within(1..16, 0);
            self.state[15] = if decrypt { input } else { *byte };
        }
    }
}

pub fn server_hash(id: &str, secret: &[u8], public_key: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut h = Sha1::new();
    h.update(id.as_bytes());
    h.update(secret);
    h.update(public_key);
    num_bigint::BigInt::from_signed_bytes_be(&h.finalize()).to_str_radix(16)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nbt_preserves_raw_slot_tags_and_rejects_bad_arrays() {
        // Root compound containing a byte array named "a".
        let data = [10, 0, 0, 7, 0, 1, b'a', 0, 0, 0, 2, 5, 6, 0, 99];
        let mut r = Reader::new(&data);
        assert_eq!(r.nbt().unwrap(), &data[..14]);
        assert_eq!(r.u8().unwrap(), 99);
        assert!(Reader::new(&[10, 0, 0, 7, 0, 0, 255, 255, 255, 255])
            .nbt()
            .is_err());
        assert!(Reader::new(&[10, 0, 0, 9, 0, 0, 0, 0, 0, 0, 1])
            .nbt()
            .is_err());
    }
    #[test]
    fn java_varint_vectors() {
        for (n, expected) in [
            (0, vec![0]),
            (127, vec![127]),
            (128, vec![128, 1]),
            (255, vec![255, 1]),
            (-1, vec![255, 255, 255, 255, 15]),
            (i32::MIN, vec![128, 128, 128, 128, 8]),
        ] {
            let mut b = vec![];
            varint(n, &mut b);
            assert_eq!(b, expected);
            assert_eq!(Reader::new(&b).varint().unwrap(), n);
        }
        assert!(Reader::new(&[255, 255, 255, 255, 127]).varint().is_err());
    }
    #[test]
    fn partial_and_coalesced_tcp_frames() {
        let a = frame(&vec![42; 300], None).unwrap();
        let b = frame(&[3, 1, 2], None).unwrap();
        let mut f = Framer::default();
        f.push(&a[..1]).unwrap();
        assert!(f.next_frame().unwrap().is_none());
        f.push(&a[1..200]).unwrap();
        assert!(f.next_frame().unwrap().is_none());
        f.push(&[&a[200..], &b].concat()).unwrap();
        assert_eq!(f.next_frame().unwrap().unwrap(), vec![42; 300]);
        assert_eq!(f.next_frame().unwrap().unwrap(), [3, 1, 2]);
        assert!(f.next_frame().unwrap().is_none());
    }
    #[test]
    fn compressed_limits() {
        for n in [1, 255, 256, 10000] {
            let p = vec![7; n];
            let f = frame(&p, Some(256)).unwrap();
            let mut r = Reader::new(&f);
            let len = r.varint().unwrap();
            assert_eq!(
                inflate(r.take(len as usize).unwrap(), Some(256)).unwrap(),
                p
            );
        }
        assert!(inflate(&[255, 255, 255, 127], Some(1)).is_err());
    }
    #[test]
    fn signed_block_positions() {
        for p in [[-1, 255, -1], [30_000_000, 64, -30_000_000], [-12, -1, 33]] {
            let mut b = vec![];
            position(p, &mut b);
            assert_eq!(Reader::new(&b).position().unwrap(), p);
        }
    }
    #[test]
    fn cfb8_nist_vector_and_fragmentation() {
        // NIST SP800-38A AES-128/CFB8 first block, with a distinct IV.
        let key = [
            0x2b, 0x7e, 0x15, 0x16, 0x28, 0xae, 0xd2, 0xa6, 0xab, 0xf7, 0x15, 0x88, 0x09, 0xcf,
            0x4f, 0x3c,
        ];
        let mut c = Cfb8::new(key);
        c.state = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let plain = [
            0x6b, 0xc1, 0xbe, 0xe2, 0x2e, 0x40, 0x9f, 0x96, 0xe9, 0x3d, 0x7e, 0x11, 0x73, 0x93,
            0x17, 0x2a,
        ];
        let mut data = plain;
        c.apply(&mut data[..3], false);
        c.apply(&mut data[3..], false);
        assert_eq!(
            data,
            [
                0x3b, 0x79, 0x42, 0x4c, 0x9c, 0x0d, 0xd4, 0x36, 0xba, 0xce, 0x9e, 0x0e, 0xd4, 0x58,
                0x6a, 0x4f
            ]
        );
        let mut d = Cfb8::new(key);
        d.state = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        d.apply(&mut data, true);
        assert_eq!(data, plain);
    }
    #[test]
    fn java_signed_sha1_vectors() {
        assert_eq!(
            server_hash("Notch", &[], &[]),
            "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48"
        );
        assert_eq!(
            server_hash("jeb_", &[], &[]),
            "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1"
        );
    }
}
