use std::collections::{HashMap, HashSet};
use std::io::{self, Cursor, Read};

use zip::{CompressionMethod, ZipArchive};

use crate::{Error, Result};

use super::{MAX_DECOMPRESSED_TOTAL, MAX_DOCX_FILE_BYTES, fmt_err};

const MAX_ENTRIES: usize = 2_000;
const MAX_CENTRAL_DIR_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PATH_LEN: usize = 240;
const MAX_PATH_DEPTH: usize = 16;

const SIG_LFH: u32 = 0x0403_4b50;
const SIG_CD: u32 = 0x0201_4b50;
const SIG_EOCD: u32 = 0x0605_4b50;
const SIG_ZIP64_LOC: u32 = 0x0706_4b50;
const SIG_ZIP64_EOCD: u32 = 0x0606_4b50;

const EXTRA_ZIP64: u16 = 0x0001;
const EXTRA_WINZIP_AES: u16 = 0x9901;

const FLAG_ENCRYPTED: u16 = 0x0001;
const FLAG_DATA_DESC: u16 = 0x0008;
const FLAG_STRONG_ENC: u16 = 0x0040;

const MAX_EOCD_WINDOW: usize = 65_535 + 22;

#[derive(Debug, Clone)]
struct PreflightEntry {
    raw_name: Vec<u8>,
    canonical: String,
    header_start: u64,
    compressed_size: u64,
    uncompressed_size: u64,
    crc32: u32,
    method: u16,
    is_dir: bool,
}

pub struct OoxmlZip<'a> {
    archive: ZipArchive<Cursor<&'a [u8]>>,
    index_by_canonical: HashMap<String, usize>,
    entries: Vec<PreflightEntry>,
    remaining_budget: u64,
}

impl<'a> OoxmlZip<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() as u64 > MAX_DOCX_FILE_BYTES {
            return Err(Error::Invalid(
                "Word document is larger than the 50 MB limit".into(),
            ));
        }
        let entries = preflight_ooxml_zip(bytes)?;
        let mut archive = ZipArchive::new(Cursor::new(bytes))
            .map_err(|_| fmt_err("docx", "not a valid Word (.docx) archive"))?;
        verify_archive_parity(&mut archive, &entries)?;
        let mut index_by_canonical = HashMap::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            if !entry.is_dir {
                index_by_canonical.insert(entry.canonical.clone(), i);
            }
        }
        Ok(Self {
            archive,
            index_by_canonical,
            entries,
            remaining_budget: MAX_DECOMPRESSED_TOTAL,
        })
    }

    pub fn part_names(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|e| !e.is_dir)
            .map(|e| e.canonical.as_str())
            .collect()
    }

    pub fn has_part(&self, canonical: &str) -> bool {
        self.index_by_canonical.contains_key(canonical)
    }

    pub fn read_part(&mut self, canonical: &str, cap: u64) -> Result<Option<Vec<u8>>> {
        let Some(&idx) = self.index_by_canonical.get(canonical) else {
            return Ok(None);
        };
        let meta = &self.entries[idx];
        if meta.uncompressed_size > cap || meta.uncompressed_size > self.remaining_budget {
            return Err(Error::Invalid(format!(
                "{canonical}: Word document part exceeds size limit"
            )));
        }
        let effective_cap = cap.min(self.remaining_budget);
        let mut file = self
            .archive
            .by_index(idx)
            .map_err(|_| fmt_err(canonical, "unreadable zip entry"))?;
        let mut out = Vec::new();
        let mut limited = (&mut file).take(effective_cap.saturating_add(1));
        limited
            .read_to_end(&mut out)
            .map_err(|_| fmt_err(canonical, "corrupt or truncated zip stream"))?;
        if out.len() as u64 > effective_cap {
            return Err(Error::Invalid(format!(
                "{canonical}: decompressed size exceeds limit"
            )));
        }
        if out.len() as u64 != meta.uncompressed_size {
            return Err(fmt_err(
                canonical,
                "decompressed size does not match archive header",
            ));
        }
        self.remaining_budget = self.remaining_budget.saturating_sub(out.len() as u64);
        Ok(Some(out))
    }
}

fn read_u16(buf: &[u8], off: usize) -> Result<u16> {
    let b: [u8; 2] = buf
        .get(off..off + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| fmt_err("docx", "truncated zip header"))?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32(buf: &[u8], off: usize) -> Result<u32> {
    let b: [u8; 4] = buf
        .get(off..off + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| fmt_err("docx", "truncated zip header"))?;
    Ok(u32::from_le_bytes(b))
}

fn contains_sig(buf: &[u8], sig: u32) -> bool {
    let needle = sig.to_le_bytes();
    buf.windows(4).any(|w| w == needle)
}

fn check_extra(extra: &[u8]) -> Result<()> {
    let mut pos = 0usize;
    while pos < extra.len() {
        if pos + 4 > extra.len() {
            return Err(fmt_err("docx", "truncated zip extra field"));
        }
        let tag = read_u16(extra, pos)?;
        let len = usize::from(read_u16(extra, pos + 2)?);
        pos += 4;
        if pos + len > extra.len() {
            return Err(fmt_err("docx", "truncated zip extra payload"));
        }
        if tag == EXTRA_ZIP64 {
            return Err(Error::Invalid(
                "ZIP64 Word archives are not supported".into(),
            ));
        }
        if tag == EXTRA_WINZIP_AES {
            return Err(crate::import::refused("legacy_or_encrypted_doc"));
        }
        pos += len;
    }
    Ok(())
}

fn normalize_zip_path(raw: &[u8]) -> Result<(String, bool)> {
    let s =
        std::str::from_utf8(raw).map_err(|_| fmt_err("docx", "non-UTF-8 path in Word archive"))?;
    if s.is_empty() || s.len() > MAX_PATH_LEN {
        return Err(fmt_err("docx", "invalid path length in Word archive"));
    }
    if s.starts_with('/') || s.contains('\\') || s.bytes().any(|b| b == 0 || b < 0x20 || b == 0x7f)
    {
        return Err(Error::Invalid("unsafe path in Word archive".into()));
    }
    let is_dir = s.ends_with('/');
    let trimmed = s.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(Error::Invalid("empty path in Word archive".into()));
    }
    let mut segs = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." {
            return Err(Error::Invalid("path traversal in Word archive".into()));
        }
        segs.push(seg);
    }
    if segs.len() > MAX_PATH_DEPTH {
        return Err(Error::Invalid("path too deep in Word archive".into()));
    }
    Ok((segs.join("/"), is_dir))
}

fn preflight_ooxml_zip(bytes: &[u8]) -> Result<Vec<PreflightEntry>> {
    let file_len = bytes.len();
    if file_len < 22 {
        return Err(crate::import::refused("not_docx"));
    }
    let window_len = file_len.min(MAX_EOCD_WINDOW);
    let window_start = file_len - window_len;
    let tail = &bytes[window_start..];
    let sig = SIG_EOCD.to_le_bytes();
    let rel_pos = (0..=tail.len() - 22)
        .rev()
        .find(|&i| tail[i..i + 4] == sig)
        .ok_or_else(|| crate::import::refused("not_docx"))?;

    let eocd = &tail[rel_pos..];
    let disk_no = read_u16(eocd, 4)?;
    let cd_disk = read_u16(eocd, 6)?;
    let entries_on_disk = read_u16(eocd, 8)?;
    let total_entries_u16 = read_u16(eocd, 10)?;
    let cd_size_u32 = read_u32(eocd, 12)?;
    let cd_offset_u32 = read_u32(eocd, 16)?;
    let comment_len = usize::from(read_u16(eocd, 20)?);

    let eocd_offset = window_start + rel_pos;
    if eocd_offset + 22 + comment_len != file_len {
        return Err(fmt_err("docx", "zip EOCD does not align with file end"));
    }
    let comment = &eocd[22..];
    if contains_sig(comment, SIG_EOCD)
        || contains_sig(comment, SIG_ZIP64_LOC)
        || contains_sig(comment, SIG_ZIP64_EOCD)
    {
        return Err(Error::Invalid("forbidden signature in zip comment".into()));
    }
    if eocd_offset >= 20 && read_u32(bytes, eocd_offset - 20)? == SIG_ZIP64_LOC {
        return Err(Error::Invalid(
            "ZIP64 Word archives are not supported".into(),
        ));
    }
    if disk_no == u16::MAX
        || cd_disk == u16::MAX
        || entries_on_disk == u16::MAX
        || total_entries_u16 == u16::MAX
        || cd_size_u32 == u32::MAX
        || cd_offset_u32 == u32::MAX
    {
        return Err(Error::Invalid("ZIP64 sentinels are not supported".into()));
    }
    if disk_no != 0 || cd_disk != 0 || entries_on_disk != total_entries_u16 {
        return Err(Error::Invalid(
            "multidisk zip archives are not supported".into(),
        ));
    }
    let total_entries = usize::from(total_entries_u16);
    let cd_size = usize::try_from(cd_size_u32).map_err(|_| fmt_err("docx", "invalid cd size"))?;
    let cd_offset =
        usize::try_from(cd_offset_u32).map_err(|_| fmt_err("docx", "invalid cd offset"))?;
    if total_entries > MAX_ENTRIES {
        return Err(Error::Invalid("Word archive has too many entries".into()));
    }
    if cd_size as u64 > MAX_CENTRAL_DIR_BYTES {
        return Err(Error::Invalid(
            "Word archive central directory is too large".into(),
        ));
    }
    if cd_offset.checked_add(cd_size) != Some(eocd_offset) {
        return Err(fmt_err("docx", "central directory does not match EOCD"));
    }

    let cd = &bytes[cd_offset..eocd_offset];
    let mut pos = 0usize;
    let mut raw_seen = HashSet::with_capacity(total_entries);
    let mut canon_seen = HashSet::with_capacity(total_entries);
    let mut entries = Vec::with_capacity(total_entries);
    let mut total_uncompressed = 0u64;

    for _ in 0..total_entries {
        if pos + 46 > cd.len() {
            return Err(fmt_err("docx", "truncated central directory entry"));
        }
        if read_u32(cd, pos)? != SIG_CD {
            return Err(fmt_err("docx", "invalid central directory signature"));
        }
        let version_made = read_u16(cd, pos + 4)?;
        let flags = read_u16(cd, pos + 8)?;
        let method = read_u16(cd, pos + 10)?;
        let crc32 = read_u32(cd, pos + 16)?;
        let comp = read_u32(cd, pos + 20)?;
        let uncomp = read_u32(cd, pos + 24)?;
        let name_len = usize::from(read_u16(cd, pos + 28)?);
        let extra_len = usize::from(read_u16(cd, pos + 30)?);
        let comment_len = usize::from(read_u16(cd, pos + 32)?);
        let disk_start = read_u16(cd, pos + 34)?;
        let ext_attr = read_u32(cd, pos + 38)?;
        let lfh_off = read_u32(cd, pos + 42)?;

        if (flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENC)) != 0 {
            return Err(crate::import::refused("legacy_or_encrypted_doc"));
        }
        if method != 0 && method != 8 {
            return Err(Error::Invalid(format!(
                "unsupported zip compression method {method}"
            )));
        }
        if disk_start != 0 || comp == u32::MAX || uncomp == u32::MAX || lfh_off == u32::MAX {
            return Err(Error::Invalid(
                "ZIP64 or multidisk entry not supported".into(),
            ));
        }
        if (version_made >> 8) == 3 {
            let mode_type = (ext_attr >> 16) & 0o170_000;
            if mode_type != 0 && mode_type != 0o100_000 && mode_type != 0o040_000 {
                return Err(Error::Invalid("special file entry in Word archive".into()));
            }
        }
        let header_end = pos + 46 + name_len + extra_len + comment_len;
        if header_end > cd.len() {
            return Err(fmt_err("docx", "central directory entry overflows"));
        }
        let raw_name = &cd[pos + 46..pos + 46 + name_len];
        let extra = &cd[pos + 46 + name_len..pos + 46 + name_len + extra_len];
        check_extra(extra)?;
        let (canonical, is_dir) = normalize_zip_path(raw_name)?;
        if !raw_seen.insert(raw_name.to_vec()) || !canon_seen.insert(canonical.clone()) {
            return Err(Error::Invalid(format!(
                "duplicate entry `{canonical}` in Word archive"
            )));
        }
        total_uncompressed = total_uncompressed.saturating_add(u64::from(uncomp));
        if total_uncompressed > MAX_DECOMPRESSED_TOTAL {
            return Err(Error::Invalid(
                "Word archive decompressed size exceeds limit".into(),
            ));
        }

        let has_data_desc = (flags & FLAG_DATA_DESC) != 0;
        check_local_header(
            bytes,
            usize::try_from(lfh_off).map_err(|_| fmt_err("docx", "invalid lfh offset"))?,
            cd_offset,
            method,
            crc32,
            comp,
            uncomp,
            has_data_desc,
            raw_name,
        )?;

        entries.push(PreflightEntry {
            raw_name: raw_name.to_vec(),
            canonical,
            header_start: u64::from(lfh_off),
            compressed_size: u64::from(comp),
            uncompressed_size: u64::from(uncomp),
            crc32,
            method,
            is_dir,
        });
        pos = header_end;
    }
    if pos != cd.len() {
        return Err(fmt_err("docx", "trailing bytes in zip central directory"));
    }
    Ok(entries)
}

#[allow(clippy::too_many_arguments)]
fn check_local_header(
    bytes: &[u8],
    lfh_off: usize,
    cd_offset: usize,
    method: u16,
    crc32: u32,
    comp: u32,
    uncomp: u32,
    has_data_desc: bool,
    raw_name: &[u8],
) -> Result<()> {
    if lfh_off + 30 > cd_offset {
        return Err(fmt_err("docx", "local header offset out of bounds"));
    }
    if read_u32(bytes, lfh_off)? != SIG_LFH {
        return Err(fmt_err("docx", "invalid local header signature"));
    }
    let l_flags = read_u16(bytes, lfh_off + 6)?;
    let l_method = read_u16(bytes, lfh_off + 8)?;
    let l_crc = read_u32(bytes, lfh_off + 14)?;
    let l_comp = read_u32(bytes, lfh_off + 18)?;
    let l_uncomp = read_u32(bytes, lfh_off + 22)?;
    let l_name_len = usize::from(read_u16(bytes, lfh_off + 26)?);
    let l_extra_len = usize::from(read_u16(bytes, lfh_off + 28)?);

    if (l_flags & (FLAG_ENCRYPTED | FLAG_STRONG_ENC)) != 0 {
        return Err(crate::import::refused("legacy_or_encrypted_doc"));
    }
    let l_has_data_desc = (l_flags & FLAG_DATA_DESC) != 0;
    if l_has_data_desc != has_data_desc {
        return Err(fmt_err(
            "docx",
            "local header data descriptor flag disagrees with central directory",
        ));
    }
    if l_comp == u32::MAX || l_uncomp == u32::MAX {
        return Err(Error::Invalid(
            "ZIP64 Word archives are not supported".into(),
        ));
    }
    if l_method != method || l_name_len != raw_name.len() {
        return Err(fmt_err(
            "docx",
            "local header does not match central directory",
        ));
    }
    if !has_data_desc && (l_crc != crc32 || l_comp != comp || l_uncomp != uncomp) {
        return Err(fmt_err(
            "docx",
            "local header sizes or CRC disagree with central directory",
        ));
    }
    let data_start = lfh_off + 30 + l_name_len + l_extra_len;
    if data_start > cd_offset {
        return Err(fmt_err(
            "docx",
            "local header overflows into central directory",
        ));
    }
    if &bytes[lfh_off + 30..lfh_off + 30 + l_name_len] != raw_name {
        return Err(fmt_err("docx", "local header filename mismatch"));
    }
    check_extra(&bytes[lfh_off + 30 + l_name_len..data_start])?;
    if data_start
        .checked_add(usize::try_from(comp).unwrap_or(usize::MAX))
        .is_none_or(|end| end > cd_offset)
    {
        return Err(fmt_err(
            "docx",
            "entry data overflows into central directory",
        ));
    }
    Ok(())
}

fn verify_archive_parity(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    entries: &[PreflightEntry],
) -> Result<()> {
    if archive.len() != entries.len() {
        return Err(fmt_err("docx", "archive entry count mismatch"));
    }
    for (idx, expect) in entries.iter().enumerate() {
        let entry = archive
            .by_index_raw(idx)
            .map_err(|_| fmt_err("docx", "archive index unreadable"))?;
        let method_ok = matches!(
            (expect.method, entry.compression()),
            (0, CompressionMethod::Stored) | (8, CompressionMethod::Deflated)
        );
        if !method_ok
            || entry.name_raw() != expect.raw_name.as_slice()
            || entry.header_start() != expect.header_start
            || entry.compressed_size() != expect.compressed_size
            || entry.size() != expect.uncompressed_size
            || entry.crc32() != expect.crc32
        {
            return Err(fmt_err("docx", "archive parser disagreed with preflight"));
        }
    }
    Ok(())
}

pub fn read_bounded_stream<R: Read>(mut reader: R, cap: u64) -> io::Result<Option<Vec<u8>>> {
    let mut out = Vec::new();
    let mut limited = (&mut reader).take(cap.saturating_add(1));
    limited.read_to_end(&mut out)?;
    if out.len() as u64 > cap {
        return Ok(None);
    }
    Ok(Some(out))
}
