//! Immutable, in-memory resource ZIPs. Only the requested entry is decompressed.
use super::valid_path;
use crate::{Error, Result, disk};
use std::{
    collections::HashMap,
    io::{Cursor, Read},
    path::Path,
};
use zip::{
    CompressionMethod, HasZipMetadata,
    read::{ArchiveOffset, Config, OwnedZipFileEntry, ZipFileEntry},
    unstable::read::ZipIterable,
};

const MAX_ENTRIES: usize = 8192;
const MAX_EXPANDED: u64 = 256 << 20;
const MAX_DIRECTORY: u64 = 8 << 20;
const INVALID: Error = Error::Invalid("Invalid resource ZIP.");

pub(super) struct Limits {
    pub(super) archive: usize,
    pub(super) entries: usize,
    pub(super) expanded: u64,
    pub(super) directory: u64,
}

pub(super) struct Archive {
    bytes: Cursor<Vec<u8>>,
    entries: HashMap<String, OwnedZipFileEntry>,
}

impl Archive {
    pub(super) fn open(path: &Path) -> Result<Self> {
        Self::open_bounded(
            path,
            Limits {
                archive: 128 << 20,
                entries: MAX_ENTRIES,
                expanded: MAX_EXPANDED,
                directory: MAX_DIRECTORY,
            },
            None,
        )
    }

    pub(super) fn open_bounded(
        path: &Path,
        limits: Limits,
        allowlist: Option<&[(&str, usize)]>,
    ) -> Result<Self> {
        let bytes = disk::read(path, limits.archive)?;
        // Read the footer before building an index. Preserve duplicate entries
        // and compare every local header with its central directory record.
        let config = Config {
            archive_offset: ArchiveOffset::Known(0),
        };
        let mut zip = ZipIterable::try_new(Cursor::new(&bytes), config)
            .map_err(|_| INVALID)?
            .enforce_header_consistency(true);
        let count = zip.len();
        let files = zip.files().map_err(|_| INVALID)?;
        let directory = files.reader_mut().position();
        // Bound index memory even for entries with large comments or extra fields.
        if count > limits.entries
            || (bytes.len() as u64).saturating_sub(directory) > limits.directory
        {
            return Err(Error::TooLarge);
        }

        let mut entries = HashMap::<String, OwnedZipFileEntry>::with_capacity(count);
        let mut ranges = Vec::with_capacity(count);
        let mut remaining = limits.expanded;
        for item in files.by_ref() {
            let entry = item.map_err(|_| INVALID)?;
            let name = check_entry(&entry)?;
            if let Some(allowlist) = allowlist {
                if entry.is_dir()
                    || entry.external_attributes() & 0x18 != 0
                    || entry.name().map_err(|_| INVALID)? != name
                    || entry.flags().as_u16() & 8 != 0
                {
                    return Err(INVALID);
                }
                let (_, limit) = allowlist
                    .iter()
                    .find(|(allowed, _)| *allowed == name)
                    .ok_or(Error::Invalid("Unexpected file in theme ZIP."))?;
                if entry.size() > *limit as u64 {
                    return Err(Error::TooLarge);
                }
            }
            remaining = remaining.checked_sub(entry.size()).ok_or(Error::TooLarge)?;
            let start = entry.get_metadata().data_start.get().ok_or(INVALID)?;
            let end = start.checked_add(entry.compressed_size()).ok_or(INVALID)?;
            ranges.push((entry.header_start(), end));
            if entries
                .insert(name.to_ascii_lowercase(), entry.into())
                .is_some()
            {
                return Err(Error::Invalid("Duplicate resource ZIP path."));
            }
        }
        // An understated count must not hide additional central directory records.
        let end = files.reader_mut().position() as usize;
        let footer = bytes.get(end..).ok_or(INVALID)?;
        if !footer.starts_with(b"PK\x05\x06") && !footer.starts_with(b"PK\x06\x06") {
            return Err(INVALID);
        }
        // Restricted packages have only allowlisted ordinary local records and
        // a standard ZIP32 footer. Reject orphaned records and trailing bytes.
        if allowlist.is_some()
            && (!footer.starts_with(b"PK\x05\x06")
                || footer.get(20..22).is_none_or(|size| {
                    footer.len() != 22 + usize::from(u16::from_le_bytes([size[0], size[1]]))
                }))
        {
            return Err(INVALID);
        }
        ranges.sort_unstable();
        let mut previous_end = 0;
        for (start, end) in ranges {
            if start < previous_end
                || end > directory
                || (allowlist.is_some() && start != previous_end)
            {
                return Err(INVALID);
            }
            previous_end = end;
        }
        if allowlist.is_some() && previous_end != directory {
            return Err(INVALID);
        }
        for name in entries.keys() {
            for (i, _) in name.match_indices('/') {
                if entries
                    .get(&name[..i])
                    .is_some_and(|parent| !parent.is_dir())
                {
                    return Err(Error::Invalid("Resource ZIP file used as a directory."));
                }
            }
        }
        Ok(Self {
            bytes: Cursor::new(bytes),
            entries,
        })
    }

    pub(super) fn read(&mut self, name: &str, limit: usize) -> Result<Option<Vec<u8>>> {
        let Some(entry) = self.entries.get(&name.to_ascii_lowercase()) else {
            return Ok(None);
        };
        // Case folding is only for detecting aliases. Lookup requires an exact match.
        if entry.name_raw() != name.as_bytes() || entry.is_dir() {
            return Ok(None);
        }
        let size = entry.size() as usize; // bounded by MAX_EXPANDED
        if size > limit {
            return Err(Error::TooLarge);
        }
        let mut file = entry
            .as_ref()
            .with_reader(&mut self.bytes, Default::default())
            .map_err(|_| INVALID)?;
        let mut bytes = vec![0; size];
        file.read_exact(&mut bytes).map_err(|_| INVALID)?;
        // Reach EOF with a nonempty buffer to force CRC verification and reject
        // extra output without allocating beyond the caller's limit.
        if file.read(&mut [0]).map_err(|_| INVALID)? != 0 {
            return Err(INVALID);
        }
        Ok(Some(bytes))
    }
}

fn check_entry<'a>(entry: &'a ZipFileEntry<'_>) -> Result<&'a str> {
    let raw = std::str::from_utf8(entry.name_raw()).map_err(|_| INVALID)?;
    let name = raw.strip_suffix('/').unwrap_or(raw);
    if !valid_path(name) {
        return Err(Error::Invalid("Unsafe resource ZIP path."));
    }
    // Reject special Unix file types regardless of creator OS, plus Windows reparse points.
    let attributes = entry.external_attributes();
    let kind = (attributes >> 16) & 0o170000;
    let expected = if entry.is_dir() { 0o040000 } else { 0o100000 };
    if (kind != 0 && kind != expected)
        || attributes & 0x400 != 0
        || (entry.is_dir() && entry.size() != 0)
    {
        return Err(Error::Invalid("Unsupported resource ZIP file type."));
    }
    if entry.encrypted()
        || entry.flags().as_u16() & 0x2040 != 0
        || !matches!(
            entry.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        )
    {
        return Err(Error::Invalid("Unsupported resource ZIP encoding."));
    }
    if entry.compression() == CompressionMethod::Stored && entry.size() != entry.compressed_size() {
        return Err(INVALID);
    }
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{
        CompressionMethod::{Deflated, Stored},
        ZipWriter,
        write::SimpleFileOptions,
    };

    fn fixture(files: &[(&str, CompressionMethod, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for &(name, method, contents) in files {
            let options = SimpleFileOptions::default().compression_method(method);
            if name.ends_with('/') {
                zip.add_directory(name, options).unwrap();
            } else {
                zip.start_file(name, options).unwrap();
                zip.write_all(contents).unwrap();
            }
        }
        zip.finish().unwrap().into_inner()
    }

    fn open(bytes: &[u8]) -> Result<Archive> {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(bytes).unwrap();
        Archive::open(file.path())
    }

    fn position(bytes: &[u8], needle: &[u8]) -> usize {
        bytes
            .windows(needle.len())
            .position(|w| w == needle)
            .unwrap()
    }

    #[test]
    fn exact_bounded_reads_and_lazy_crc() {
        let mut bytes = fixture(&[
            ("assets/", Stored, b""),
            ("assets/tile.png", Deflated, b"tile"),
            ("metadata", Stored, b"info"),
            ("unused", Stored, b"unused payload"),
        ]);
        let pos = position(&bytes, b"unused payload");
        bytes[pos] ^= 1;
        let mut zip = open(&bytes).unwrap();
        assert_eq!(zip.read("assets", 1).unwrap(), None);
        assert_eq!(zip.read("Metadata", 4).unwrap(), None);
        assert!(matches!(
            zip.read("assets/tile.png", 3),
            Err(Error::TooLarge)
        ));
        assert_eq!(zip.read("assets/tile.png", 4).unwrap().unwrap(), b"tile");
        assert!(zip.read("unused", 100).is_err());
        assert_eq!(zip.read("metadata", 4).unwrap().unwrap(), b"info");
        assert_eq!(zip.read("assets/tile.png", 4).unwrap().unwrap(), b"tile");
    }

    #[test]
    fn rejects_aliases_traversal_and_links() {
        for name in [
            "../file", "a/../b", "/abs", "C:/test", "a\\b", "aux.txt", "a//",
        ] {
            assert!(open(&fixture(&[(name, Stored, b"")])).is_err(), "{name}");
        }
        for name in ["FILE", "file/", "file/child"] {
            assert!(open(&fixture(&[("file", Stored, b""), (name, Stored, b"")])).is_err());
        }
        let mut bytes = fixture(&[("one", Stored, b""), ("two", Stored, b"")]);
        for _ in 0..2 {
            let i = position(&bytes, b"two");
            bytes[i..i + 3].copy_from_slice(b"one");
        }
        assert!(open(&bytes).is_err());
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.add_symlink("link", "tile", SimpleFileOptions::default())
            .unwrap();
        assert!(open(&zip.finish().unwrap().into_inner()).is_err());
    }

    #[test]
    fn rejects_encryption_unsupported_methods_and_inconsistent_headers() {
        let bytes = fixture(&[("file", Stored, b"contents")]);
        let central = position(&bytes, b"PK\x01\x02");
        for (field, value) in [(6, 1), (8, 12)] {
            let mut bad = bytes.clone();
            bad[field] = value;
            bad[central + field + 2] = value;
            assert!(open(&bad).is_err());
        }
        let mut bad = bytes;
        bad[30] = b'x';
        assert!(open(&bad).is_err());
    }

    #[test]
    fn rejects_false_expanded_sizes_and_total_overflow() {
        let bytes = fixture(&[("one", Deflated, b"tile"), ("two", Stored, b"x")]);
        let central = position(&bytes, b"PK\x01\x02");
        for size in [3u32, 5, MAX_EXPANDED as u32] {
            let mut bad = bytes.clone();
            for pos in [22, central + 24] {
                bad[pos..pos + 4].copy_from_slice(&size.to_le_bytes());
            }
            if size as u64 == MAX_EXPANDED {
                assert!(matches!(open(&bad), Err(Error::TooLarge)));
            } else {
                assert!(open(&bad).unwrap().read("one", 5).is_err());
            }
        }
    }

    #[test]
    fn rejects_out_of_range_offsets_and_false_counts() {
        let bytes = fixture(&[("one", Stored, b""), ("two", Stored, b"")]);
        let central = position(&bytes, b"PK\x01\x02");
        let footer = position(&bytes, b"PK\x05\x06");
        for pos in [central + 42, footer + 16] {
            let mut bad = bytes.clone();
            bad[pos..pos + 4].copy_from_slice(&100_000u32.to_le_bytes());
            assert!(open(&bad).is_err());
        }
        let mut bad = bytes;
        bad[footer + 8..footer + 12].copy_from_slice(&[1, 0, 1, 0]);
        assert!(open(&bad).is_err());

        // Supply enough physical space for a plausible oversized directory.
        let count = (MAX_ENTRIES + 1) as u16;
        let size = count as u32 * 46;
        let mut bad = vec![0; size as usize];
        bad[..4].copy_from_slice(b"PK\x01\x02");
        bad.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        bad.extend_from_slice(&count.to_le_bytes());
        bad.extend_from_slice(&count.to_le_bytes());
        bad.extend_from_slice(&size.to_le_bytes());
        bad.extend_from_slice(&[0; 6]);
        assert!(matches!(open(&bad), Err(Error::TooLarge)));
    }
}
