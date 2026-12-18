use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

use zip::CompressionMethod;
use zip::ZipArchive;

use crate::{Error, Result};

pub const MAX_BACKUP_ZIP_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_UNCOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_SINGLE_FILE_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_YAML_BYTES: u64 = 1024 * 1024;
pub const MAX_TEXT_TOTAL_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ARCHIVE_ENTRIES: usize = 10_000;
pub const MAX_CENTRAL_DIR_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_PATH_DEPTH: usize = 16;
pub const MAX_PATH_LEN: usize = 240;

const SIG_LFH: u32 = 0x0403_4b50;
const SIG_CD: u32 = 0x0201_4b50;
const SIG_EOCD: u32 = 0x0605_4b50;
const SIG_ZIP64_LOC: u32 = 0x0706_4b50;
const SIG_ZIP64_EOCD: u32 = 0x0606_4b50;

const EXTRA_ZIP64: u16 = 0x0001;
const EXTRA_NTFS: u16 = 0x000a;
const EXTRA_EXTENDED_TIMESTAMP: u16 = 0x5455;
const EXTRA_UNICODE_COMMENT: u16 = 0x6375;
const EXTRA_UNICODE_PATH: u16 = 0x7075;
const EXTRA_WINZIP_AES: u16 = 0x9901;

const MAX_EOCD_WINDOW: u64 = 65_535 + 22;

pub struct BoundedWriter<W> {
    inner: W,
    max: u64,
    pos: u64,
    high: u64,
    overflowed: bool,
}

impl<W> BoundedWriter<W> {
    pub fn new(inner: W, max: u64) -> Self {
        Self {
            inner,
            max,
            pos: 0,
            high: 0,
            overflowed: false,
        }
    }

    pub fn overflowed(&self) -> bool {
        self.overflowed
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}

impl<W: Write> Write for BoundedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let end = self.pos.saturating_add(buf.len() as u64);
        if end > self.max {
            self.overflowed = true;
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "backup archive exceeds maximum size",
            ));
        }
        let n = self.inner.write(buf)?;
        self.pos = self.pos.saturating_add(n as u64);
        if self.pos > self.high {
            self.high = self.pos;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<W: Seek> Seek for BoundedWriter<W> {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let next = self.inner.seek(style)?;
        if next > self.max {
            self.overflowed = true;
            return Err(io::Error::new(
                io::ErrorKind::FileTooLarge,
                "backup archive exceeds maximum size",
            ));
        }
        self.pos = next;
        if self.pos > self.high {
            self.high = self.pos;
        }
        Ok(next)
    }
}

#[derive(Debug, Clone)]
pub struct PreflightEntry {
    pub raw_name: Vec<u8>,
    pub cd_header_start: u64,
    pub header_start: u64,
    pub data_start: u64,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub crc32: u32,
    pub method: u16,
    pub unix_mode: Option<u32>,
}

fn read_u16_le(buf: &[u8], off: usize) -> Result<u16> {
    let bytes: [u8; 2] = buf
        .get(off..off + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| Error::Invalid("truncated zip header".into()))?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32> {
    let bytes: [u8; 4] = buf
        .get(off..off + 4)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| Error::Invalid("truncated zip header".into()))?;
    Ok(u32::from_le_bytes(bytes))
}

fn contains_sig(haystack: &[u8], sig: u32) -> bool {
    let needle = sig.to_le_bytes();
    haystack.windows(4).any(|w| w == needle)
}

fn check_extra_tlv(extra: &[u8]) -> Result<()> {
    let mut pos = 0usize;
    while pos < extra.len() {
        if pos + 4 > extra.len() {
            return Err(Error::Invalid("truncated zip extra field".into()));
        }
        let tag = read_u16_le(extra, pos)?;
        let len_u16 = read_u16_le(extra, pos + 2)?;
        let len = usize::from(len_u16);
        pos += 4;
        if pos + len > extra.len() {
            return Err(Error::Invalid("truncated zip extra payload".into()));
        }
        let payload = &extra[pos..pos + len];
        if matches!(
            tag,
            EXTRA_ZIP64 | EXTRA_UNICODE_COMMENT | EXTRA_UNICODE_PATH | EXTRA_WINZIP_AES
        ) {
            return Err(Error::Invalid(format!(
                "unsupported zip extra field 0x{tag:04x}"
            )));
        }
        if tag == EXTRA_EXTENDED_TIMESTAMP {
            let mut cursor = io::Cursor::new(payload);
            zip::extra_fields::ExtendedTimestamp::try_from_reader(&mut cursor, len_u16)
                .map_err(|_| Error::Invalid("invalid zip extended timestamp extra field".into()))?;
        } else if tag == EXTRA_NTFS {
            let mut cursor = io::Cursor::new(payload);
            zip::extra_fields::Ntfs::try_from_reader(&mut cursor, len_u16)
                .map_err(|_| Error::Invalid("invalid zip NTFS extra field".into()))?;
        }
        pos += len;
    }
    Ok(())
}

struct EocdInfo {
    eocd_offset: u64,
    total_entries: usize,
    cd_size: u64,
    cd_offset: u64,
}

fn find_and_check_eocd(file: &mut File, file_len: u64) -> Result<EocdInfo> {
    if file_len < 22 {
        return Err(Error::Invalid("archive is too small to be a zip".into()));
    }
    if file_len > MAX_BACKUP_ZIP_BYTES {
        return Err(Error::BackupTooLarge);
    }
    let window_len = file_len.min(MAX_EOCD_WINDOW) as usize;
    let window_start = file_len - window_len as u64;
    file.seek(SeekFrom::Start(window_start))
        .map_err(|source| Error::Io {
            path: "backup.zip".into(),
            source,
        })?;
    let mut tail = vec![0u8; window_len];
    file.read_exact(&mut tail).map_err(|source| Error::Io {
        path: "backup.zip".into(),
        source,
    })?;

    let sig = SIG_EOCD.to_le_bytes();
    let rel_pos = (0..=tail.len() - 22)
        .rev()
        .find(|&i| tail[i..i + 4] == sig)
        .ok_or_else(|| Error::Invalid("zip end-of-central-directory not found".into()))?;

    let eocd = &tail[rel_pos..];
    let disk_no = read_u16_le(eocd, 4)?;
    let cd_disk = read_u16_le(eocd, 6)?;
    let entries_on_disk = read_u16_le(eocd, 8)?;
    let total_entries_u16 = read_u16_le(eocd, 10)?;
    let cd_size_u32 = read_u32_le(eocd, 12)?;
    let cd_offset_u32 = read_u32_le(eocd, 16)?;
    let comment_len = usize::from(read_u16_le(eocd, 20)?);

    let eocd_offset = window_start + rel_pos as u64;
    if eocd_offset + 22 + comment_len as u64 != file_len {
        return Err(Error::Invalid(
            "zip EOCD does not align with file end".into(),
        ));
    }
    let comment = &eocd[22..];
    if contains_sig(comment, SIG_EOCD)
        || contains_sig(comment, SIG_ZIP64_LOC)
        || contains_sig(comment, SIG_ZIP64_EOCD)
    {
        return Err(Error::Invalid("forbidden signature in zip comment".into()));
    }
    if eocd_offset >= 20 {
        let mut loc_sig = [0u8; 4];
        file.seek(SeekFrom::Start(eocd_offset - 20))
            .map_err(|source| Error::Io {
                path: "backup.zip".into(),
                source,
            })?;
        file.read_exact(&mut loc_sig).map_err(|source| Error::Io {
            path: "backup.zip".into(),
            source,
        })?;
        if u32::from_le_bytes(loc_sig) == SIG_ZIP64_LOC {
            return Err(Error::Invalid("ZIP64 archives are not supported".into()));
        }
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
    let cd_size = u64::from(cd_size_u32);
    let cd_offset = u64::from(cd_offset_u32);
    if total_entries > MAX_ARCHIVE_ENTRIES {
        return Err(Error::Invalid("archive has too many entries".into()));
    }
    if cd_size > MAX_CENTRAL_DIR_BYTES {
        return Err(Error::Invalid(
            "archive central directory is too large".into(),
        ));
    }
    if cd_offset.checked_add(cd_size) != Some(eocd_offset) {
        return Err(Error::Invalid(
            "central directory does not match EOCD".into(),
        ));
    }
    Ok(EocdInfo {
        eocd_offset,
        total_entries,
        cd_size,
        cd_offset,
    })
}

struct CdEntryMeta<'a> {
    header_start: u64,
    flags: u16,
    method: u16,
    crc: u32,
    comp: u64,
    uncomp: u64,
    name: &'a [u8],
    cd_offset: u64,
}

fn check_local_header(file: &mut File, meta: &CdEntryMeta<'_>) -> Result<(u64, u64)> {
    if meta.header_start + 30 > meta.cd_offset {
        return Err(Error::Invalid("local header offset out of bounds".into()));
    }
    file.seek(SeekFrom::Start(meta.header_start))
        .map_err(|source| Error::Io {
            path: "backup.zip".into(),
            source,
        })?;
    let mut lfh = [0u8; 30];
    file.read_exact(&mut lfh).map_err(|source| Error::Io {
        path: "backup.zip".into(),
        source,
    })?;
    if read_u32_le(&lfh, 0)? != SIG_LFH {
        return Err(Error::Invalid(
            "invalid zip local file header signature".into(),
        ));
    }
    let lfh_flags = read_u16_le(&lfh, 6)?;
    let lfh_method = read_u16_le(&lfh, 8)?;
    let lfh_crc = read_u32_le(&lfh, 14)?;
    let lfh_comp = u64::from(read_u32_le(&lfh, 18)?);
    let lfh_uncomp = u64::from(read_u32_le(&lfh, 22)?);
    let lfh_name_len = usize::from(read_u16_le(&lfh, 26)?);
    let lfh_extra_len = usize::from(read_u16_le(&lfh, 28)?);

    if lfh_flags != meta.flags
        || lfh_method != meta.method
        || lfh_crc != meta.crc
        || lfh_comp != meta.comp
        || lfh_uncomp != meta.uncomp
        || lfh_name_len != meta.name.len()
    {
        return Err(Error::Invalid(
            "zip local header mismatches central directory".into(),
        ));
    }
    let data_start = meta
        .header_start
        .checked_add(30)
        .and_then(|v| v.checked_add(lfh_name_len as u64))
        .and_then(|v| v.checked_add(lfh_extra_len as u64))
        .ok_or_else(|| Error::Invalid("zip local header overflow".into()))?;
    let lfh_end = data_start
        .checked_add(meta.comp)
        .ok_or_else(|| Error::Invalid("zip entry span overflow".into()))?;
    if lfh_end > meta.cd_offset {
        return Err(Error::Invalid(
            "zip entry extends past central directory".into(),
        ));
    }

    let mut lfh_name = vec![0u8; lfh_name_len];
    file.read_exact(&mut lfh_name).map_err(|source| Error::Io {
        path: "backup.zip".into(),
        source,
    })?;
    if lfh_name != meta.name {
        return Err(Error::Invalid(
            "zip local filename mismatches central directory".into(),
        ));
    }
    let mut lfh_extra = vec![0u8; lfh_extra_len];
    file.read_exact(&mut lfh_extra)
        .map_err(|source| Error::Io {
            path: "backup.zip".into(),
            source,
        })?;
    check_extra_tlv(&lfh_extra)?;
    Ok((data_start, lfh_end))
}

pub fn preflight_zip(file: &mut File) -> Result<Vec<PreflightEntry>> {
    let file_len = file
        .metadata()
        .map_err(|source| Error::Io {
            path: "backup.zip".into(),
            source,
        })?
        .len();
    let eocd = find_and_check_eocd(file, file_len)?;
    let _ = eocd.eocd_offset;

    file.seek(SeekFrom::Start(eocd.cd_offset))
        .map_err(|source| Error::Io {
            path: "backup.zip".into(),
            source,
        })?;
    let mut cd = vec![0u8; eocd.cd_size as usize];
    file.read_exact(&mut cd).map_err(|source| Error::Io {
        path: "backup.zip".into(),
        source,
    })?;

    let mut entries = Vec::with_capacity(eocd.total_entries);
    let mut spans: Vec<(u64, u64)> = Vec::with_capacity(eocd.total_entries);
    let mut raw_names: HashSet<Vec<u8>> = HashSet::with_capacity(eocd.total_entries);
    let mut cursor = 0usize;

    while cursor < cd.len() {
        if cursor + 46 > cd.len() {
            return Err(Error::Invalid(
                "truncated zip central directory entry".into(),
            ));
        }
        let cd_header_start = eocd.cd_offset + cursor as u64;
        if read_u32_le(&cd, cursor)? != SIG_CD {
            return Err(Error::Invalid(
                "invalid zip central directory signature".into(),
            ));
        }
        let version_made = read_u16_le(&cd, cursor + 4)?;
        let flags = read_u16_le(&cd, cursor + 8)?;
        let method = read_u16_le(&cd, cursor + 10)?;
        let crc32 = read_u32_le(&cd, cursor + 16)?;
        let comp_u32 = read_u32_le(&cd, cursor + 20)?;
        let uncomp_u32 = read_u32_le(&cd, cursor + 24)?;
        let name_len = usize::from(read_u16_le(&cd, cursor + 28)?);
        let extra_len = usize::from(read_u16_le(&cd, cursor + 30)?);
        let comment_len = usize::from(read_u16_le(&cd, cursor + 32)?);
        let disk_start = read_u16_le(&cd, cursor + 34)?;
        let ext_attrs = read_u32_le(&cd, cursor + 38)?;
        let lfh_off_u32 = read_u32_le(&cd, cursor + 42)?;

        if (flags & 0x0001) != 0 {
            return Err(Error::Invalid(
                "encrypted zip entries are not supported".into(),
            ));
        }
        if (flags & 0x0008) != 0 {
            return Err(Error::Invalid(
                "zip data descriptors are not supported".into(),
            ));
        }
        if method != 0 && method != 8 {
            return Err(Error::Invalid("unsupported zip compression method".into()));
        }
        if disk_start != 0 {
            return Err(Error::Invalid("multidisk zip entry not supported".into()));
        }
        if comp_u32 == u32::MAX || uncomp_u32 == u32::MAX || lfh_off_u32 == u32::MAX {
            return Err(Error::Invalid(
                "ZIP64 entry sentinels are not supported".into(),
            ));
        }
        let rec_end = cursor + 46 + name_len + extra_len + comment_len;
        if rec_end > cd.len() {
            return Err(Error::Invalid(
                "truncated zip central directory variable fields".into(),
            ));
        }
        let raw_name = cd[cursor + 46..cursor + 46 + name_len].to_vec();
        let extra = &cd[cursor + 46 + name_len..cursor + 46 + name_len + extra_len];
        check_extra_tlv(extra)?;

        if !raw_names.insert(raw_name.clone()) {
            return Err(Error::Invalid("duplicate entry name in archive".into()));
        }

        let comp = u64::from(comp_u32);
        let uncomp = u64::from(uncomp_u32);
        let header_start = u64::from(lfh_off_u32);
        let (data_start, lfh_end) = check_local_header(
            file,
            &CdEntryMeta {
                header_start,
                flags,
                method,
                crc: crc32,
                comp,
                uncomp,
                name: &raw_name,
                cd_offset: eocd.cd_offset,
            },
        )?;
        spans.push((header_start, lfh_end));

        let host_os = (version_made >> 8) as u8;
        let unix_mode = matches!(host_os, 3 | 19).then_some(ext_attrs >> 16);
        entries.push(PreflightEntry {
            raw_name,
            cd_header_start,
            header_start,
            data_start,
            compressed_size: comp,
            uncompressed_size: uncomp,
            crc32,
            method,
            unix_mode,
        });
        cursor = rec_end;
    }

    if entries.len() != eocd.total_entries {
        return Err(Error::Invalid(
            "central directory entry count mismatch".into(),
        ));
    }

    spans.sort_by_key(|&(start, _)| start);
    if spans.is_empty() {
        if eocd.cd_offset != 0 {
            return Err(Error::Invalid(
                "unexpected prefix before empty archive".into(),
            ));
        }
    } else {
        if spans[0].0 != 0 {
            return Err(Error::Invalid(
                "unexpected prefix before first zip entry".into(),
            ));
        }
        for pair in spans.windows(2) {
            if pair[0].1 != pair[1].0 {
                return Err(Error::Invalid(
                    "non-contiguous or overlapping zip entries".into(),
                ));
            }
        }
        if spans.last().map(|&(_, end)| end) != Some(eocd.cd_offset) {
            return Err(Error::Invalid(
                "unexpected gap before central directory".into(),
            ));
        }
    }

    file.seek(SeekFrom::Start(0)).map_err(|source| Error::Io {
        path: "backup.zip".into(),
        source,
    })?;
    Ok(entries)
}

pub fn verify_archive_parity(
    archive: &mut ZipArchive<File>,
    preflight: &[PreflightEntry],
) -> Result<()> {
    if archive.offset() != 0 || archive.len() != preflight.len() {
        return Err(Error::Invalid("zip archive layout mismatch".into()));
    }
    for (idx, exp) in preflight.iter().enumerate() {
        let entry = archive
            .by_index(idx)
            .map_err(|e| Error::Invalid(format!("cannot open zip entry: {e}")))?;
        let method_ok = match exp.method {
            0 => entry.compression() == CompressionMethod::Stored,
            8 => entry.compression() == CompressionMethod::Deflated,
            _ => false,
        };
        if !method_ok
            || entry.name_raw() != exp.raw_name.as_slice()
            || entry.central_header_start() != exp.cd_header_start
            || entry.header_start() != exp.header_start
            || entry.data_start() != Some(exp.data_start)
            || entry.size() != exp.uncompressed_size
            || entry.compressed_size() != exp.compressed_size
            || entry.crc32() != exp.crc32
        {
            return Err(Error::Invalid("zip entry metadata mismatch".into()));
        }
        if let Some(mode) = entry.unix_mode() {
            let ftype = mode & 0o170_000;
            if !matches!(ftype, 0 | 0o100_000 | 0o040_000) {
                return Err(Error::Invalid("unsupported file type in archive".into()));
            }
        }
    }
    Ok(())
}
