//! Minimal ZIP container reader/writer for OPC (`.docx`) packages.
//!
//! Reader: STORE (0) and DEFLATE (8), central-directory driven, CRC checked.
//! Writer: STORE entries with UTF-8 names, fixed DOS timestamp, no ZIP64.

use std::collections::BTreeMap;

use crate::crc32::crc32;
use crate::deflate::inflate_raw;
use crate::error::{Error, Result};

const SIG_LOCAL: u32 = 0x0403_4b50;
const SIG_CENTRAL: u32 = 0x0201_4b50;
const SIG_EOCD: u32 = 0x0605_4b50;
const MAX_ENTRY_SIZE: usize = 512 * 1024 * 1024;
const DOS_TIME: u16 = 0x6000; // 12:00:00
const DOS_DATE: u16 = 0x5D96; // 2026-12-22

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub crc32: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct ZipArchive {
    pub entries: BTreeMap<String, ZipEntry>,
}

fn u16_at(d: &[u8], o: usize) -> Result<u16> {
    d.get(o..o + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| Error::Zip("unexpected end of archive".into()))
}

fn u32_at(d: &[u8], o: usize) -> Result<u32> {
    d.get(o..o + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| Error::Zip("unexpected end of archive".into()))
}

impl ZipArchive {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 22 {
            return Err(Error::Zip("file too small to be a ZIP archive".into()));
        }
        let min = bytes.len().saturating_sub(22 + 65535);
        let mut eocd = None;
        let mut i = bytes.len() - 22;
        loop {
            if u32_at(bytes, i)? == SIG_EOCD {
                let comment_len = u16_at(bytes, i + 20)? as usize;
                if i + 22 + comment_len == bytes.len() {
                    eocd = Some(i);
                    break;
                }
            }
            if i == min {
                break;
            }
            i -= 1;
        }
        let eocd = eocd.ok_or_else(|| Error::Zip("end of central directory not found".into()))?;
        let entries_total = u16_at(bytes, eocd + 10)? as usize;
        let cd_size = u32_at(bytes, eocd + 12)? as usize;
        let cd_offset = u32_at(bytes, eocd + 16)? as usize;
        if entries_total == 0xFFFF || cd_size == 0xFFFF_FFFF || cd_offset == 0xFFFF_FFFF {
            return Err(Error::Zip("ZIP64 archives are not supported".into()));
        }
        if cd_offset.checked_add(cd_size).map_or(true, |e| e > bytes.len()) {
            return Err(Error::Zip("central directory outside file".into()));
        }
        let mut entries = BTreeMap::new();
        let mut p = cd_offset;
        for _ in 0..entries_total {
            if u32_at(bytes, p)? != SIG_CENTRAL {
                return Err(Error::Zip("bad central directory signature".into()));
            }
            let flags = u16_at(bytes, p + 8)?;
            let method = u16_at(bytes, p + 10)?;
            let crc = u32_at(bytes, p + 16)?;
            let comp_size = u32_at(bytes, p + 20)? as usize;
            let uncomp_size = u32_at(bytes, p + 24)? as usize;
            let name_len = u16_at(bytes, p + 28)? as usize;
            let extra_len = u16_at(bytes, p + 30)? as usize;
            let comment_len = u16_at(bytes, p + 32)? as usize;
            let local_off = u32_at(bytes, p + 42)? as usize;
            let name_bytes = bytes
                .get(p + 46..p + 46 + name_len)
                .ok_or_else(|| Error::Zip("truncated entry name".into()))?;
            let name = String::from_utf8_lossy(name_bytes).into_owned();
            p += 46 + name_len + extra_len + comment_len;
            if flags & 0x0001 != 0 {
                return Err(Error::Zip(format!("encrypted entry not supported: {name}")));
            }
            if comp_size == 0xFFFF_FFFF || uncomp_size == 0xFFFF_FFFF || local_off == 0xFFFF_FFFF {
                return Err(Error::Zip("ZIP64 entry not supported".into()));
            }
            if uncomp_size > MAX_ENTRY_SIZE {
                return Err(Error::Zip(format!("entry too large: {name}")));
            }
            if u32_at(bytes, local_off)? != SIG_LOCAL {
                return Err(Error::Zip(format!("bad local header for {name}")));
            }
            let l_name = u16_at(bytes, local_off + 26)? as usize;
            let l_extra = u16_at(bytes, local_off + 28)? as usize;
            let data_start = local_off + 30 + l_name + l_extra;
            let comp = bytes
                .get(data_start..data_start + comp_size)
                .ok_or_else(|| Error::Zip(format!("truncated data for {name}")))?;
            let data = match method {
                0 => {
                    if comp.len() != uncomp_size {
                        return Err(Error::Zip(format!("stored size mismatch for {name}")));
                    }
                    comp.to_vec()
                }
                8 => {
                    let out = inflate_raw(comp, uncomp_size)?;
                    if out.len() != uncomp_size {
                        return Err(Error::Zip(format!(
                            "inflated size mismatch for {name}: {} != {uncomp_size}",
                            out.len()
                        )));
                    }
                    out
                }
                other => {
                    return Err(Error::Zip(format!(
                        "compression method {other} not supported for {name}"
                    )))
                }
            };
            if crc32(&data) != crc {
                return Err(Error::Zip(format!("CRC-32 mismatch for {name}")));
            }
            entries.insert(
                name.clone(),
                ZipEntry {
                    name,
                    method,
                    crc32: crc,
                    data,
                },
            );
        }
        Ok(Self { entries })
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries.get(name).map(|e| e.data.as_slice())
    }

    pub fn names(&self) -> Vec<&str> {
        self.entries.keys().map(String::as_str).collect()
    }
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// Serialize named byte blobs as a STORE-only ZIP archive.
pub fn write_zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    let mut count: u16 = 0;
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        // local file header
        push_u32(&mut out, SIG_LOCAL);
        push_u16(&mut out, 20);
        push_u16(&mut out, 0x0800); // UTF-8 names
        push_u16(&mut out, 0);
        push_u16(&mut out, DOS_TIME);
        push_u16(&mut out, DOS_DATE);
        push_u32(&mut out, crc);
        push_u32(&mut out, size);
        push_u32(&mut out, size);
        push_u16(&mut out, name_bytes.len() as u16);
        push_u16(&mut out, 0);
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(data);
        // central directory record
        push_u32(&mut central, SIG_CENTRAL);
        push_u16(&mut central, 20);
        push_u16(&mut central, 20);
        push_u16(&mut central, 0x0800);
        push_u16(&mut central, 0);
        push_u16(&mut central, DOS_TIME);
        push_u16(&mut central, DOS_DATE);
        push_u32(&mut central, crc);
        push_u32(&mut central, size);
        push_u32(&mut central, size);
        push_u16(&mut central, name_bytes.len() as u16);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u16(&mut central, 0);
        push_u32(&mut central, 0);
        push_u32(&mut central, offset);
        central.extend_from_slice(name_bytes);
        count = count.wrapping_add(1);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    push_u32(&mut out, SIG_EOCD);
    push_u16(&mut out, 0);
    push_u16(&mut out, 0);
    push_u16(&mut out, count);
    push_u16(&mut out, count);
    push_u32(&mut out, cd_size);
    push_u32(&mut out, cd_offset);
    push_u16(&mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_store_zip() {
        let entries = vec![
            ("a.txt".to_string(), b"hello".to_vec()),
            ("dir/b.xml".to_string(), b"<x>1</x>".to_vec()),
        ];
        let bytes = write_zip(&entries);
        let z = ZipArchive::read(&bytes).unwrap();
        assert_eq!(z.get("a.txt").unwrap(), b"hello");
        assert_eq!(z.get("dir/b.xml").unwrap(), b"<x>1</x>");
        assert_eq!(z.names().len(), 2);
    }
}
