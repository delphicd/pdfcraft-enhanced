//! The font families installed on this machine, so Preferences ▸ Appearance can name one of them.
//!
//! Only each file's header, table directory and `name` table are read: a font directory holds
//! hundreds of files and a Chinese collection is tens of megabytes, so reading them all just to
//! list their names would take minutes and gigabytes. The bytes of the one family the user picks
//! are read later, through [`InstalledFont::read`]. Like every other installed face (AGENTS.md
//! §1.4) it is read at runtime and never embedded, shipped, committed or copied into a PDF or a
//! published screenshot, and `PDFCRAFT_SYSTEM_FONTS=0` hides the whole list.

use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

/// Font files looked at; a machine with more does not wait longer.
const MAX_FILES: usize = 2048;
/// Directories walked below each font root.
const MAX_DEPTH: usize = 4;
/// Tables in one font: more than this is not a font, it is a hostile number.
const MAX_TABLES: usize = 256;
/// Faces tried in a collection (`.ttc`), as in `system_font`.
const MAX_FACES: usize = 32;
/// The `name` table is a few kilobytes; a bigger one is not read.
const MAX_NAME_TABLE: u64 = 1 << 20;
/// The bytes of one chosen font file, the same bound `system_font` reads collections with.
const MAX_FONT_BYTES: u64 = 96 << 20;

/// One named family: the words it answers to, the file it lives in, and which face of that file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledFont {
    /// The name shown in the list: the first of [`Self::names`], so a font whose table starts with
    /// its English record is listed in English.
    pub family: String,
    /// Every family word this face answers to: its preferred and legacy family names in each
    /// language it carries (`宋体` and `SimSun`), then its PostScript name (`SimSun`), deduplicated
    /// the way [`normalize`] folds. A person typing any of them means this face.
    pub names: Vec<String>,
    pub path: PathBuf,
    /// The face index inside the file, for a collection such as `simsun.ttc`.
    pub index: u32,
}

impl InstalledFont {
    /// The file's bytes and this family's face index, or `None` when the file is gone, is bigger
    /// than [`MAX_FONT_BYTES`], or cannot be read.
    pub fn read(&self) -> Option<(Arc<Vec<u8>>, u32)> {
        let bytes = read_bounded(&self.path, MAX_FONT_BYTES)?;
        Some((Arc::new(bytes), self.index))
    }
}

/// Whether installed faces may be read at all in this process: `PDFCRAFT_SYSTEM_FONTS=0` says no,
/// which is how `cargo xtask screenshots` keeps a machine's fonts out of published pictures.
pub fn installed_fonts_allowed() -> bool {
    !cfg!(target_arch = "wasm32") && !std::env::var_os("PDFCRAFT_SYSTEM_FONTS").is_some_and(|v| v == "0")
}

/// Every family name the machine answers to, sorted, read once per process. Empty in a browser,
/// when installed faces are switched off, or when no font directory exists.
pub fn list() -> Vec<InstalledFont> {
    static CACHE: OnceLock<Mutex<Option<Vec<InstalledFont>>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(|| Mutex::new(None)).lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(list) = cache.as_ref() {
        return list.clone();
    }
    let list = scan();
    *cache = Some(list.clone());
    list
}

/// The installed family `name` asks for: an exact name match first (spaces, case and hyphens
/// ignored, as Windows' own font dialog treats them), then one that starts with it, then one that
/// contains it, then the file's own name (`simsun` finds `simsun.ttc`). Every name a face carries
/// counts, so `宋体` and `SimSun` both find the face that has both. `None` when nothing fits,
/// which the caller shows as its own message rather than silently using another font.
pub fn find(name: &str) -> Option<InstalledFont> {
    let key = normalize(name);
    if key.is_empty() {
        return None;
    }
    let fonts = list();
    for step in 0..4 {
        for font in &fonts {
            let names: Vec<String> = font.names.iter().map(|n| normalize(n)).collect();
            let hit = match step {
                0 => names.contains(&key),
                1 => names.iter().any(|n| n.starts_with(&key)),
                2 => names.iter().any(|n| n.contains(&key)),
                // The file stem, so `msyh`, `MSYH` and `msyh.ttc` all find Microsoft YaHei even
                // when its family name is localized (`微软雅黑`).
                _ => Path::new(&font.path).file_stem().and_then(|s| s.to_str()).is_some_and(|s| normalize(s) == key),
            };
            if hit {
                return Some(font.clone());
            }
        }
    }
    None
}

/// Lowercase, with the spaces, hyphens and underscores a family name is written both ways with
/// (`MS Mincho` / `MS-Mincho`, `PingFang SC` / `PingFang_SC`) taken out.
fn normalize(name: &str) -> String {
    name.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | '\u{0}')).flat_map(char::to_lowercase).collect()
}

fn scan() -> Vec<InstalledFont> {
    if !installed_fonts_allowed() {
        return Vec::new();
    }
    let mut seen = 0usize;
    // (folded family, file, face index) is the identity of a choice; the fold and the display
    // name are kept side by side so the dedupe never normalizes the same name twice.
    let mut taken: std::collections::HashSet<(String, PathBuf, u32)> = std::collections::HashSet::new();
    let mut found: Vec<(String, InstalledFont)> = Vec::new();
    for root in roots() {
        walk(&root, MAX_DEPTH, &mut |path| {
            if seen >= MAX_FILES {
                return;
            }
            seen += 1;
            for (index, names) in families(path) {
                let Some(family) = names.first() else { continue };
                let key = normalize(family);
                if !taken.insert((key.clone(), path.to_path_buf(), index)) {
                    continue;
                }
                found.push((key, InstalledFont { family: family.clone(), names, path: path.to_path_buf(), index }));
            }
        });
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.family.cmp(&b.1.family)).then_with(|| a.1.path.cmp(&b.1.path)));
    found.into_iter().map(|(_, font)| font).collect()
}

/// The font directories of this platform, including a Windows user's own fonts and a macOS
/// user's `~/Library/Fonts`.
fn roots() -> Vec<PathBuf> {
    if cfg!(target_os = "windows") {
        let windir =
            std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot")).map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let mut out = vec![windir.join("Fonts")];
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            out.push(PathBuf::from(local).join("Microsoft").join("Windows").join("Fonts"));
        }
        out
    } else if cfg!(target_os = "macos") {
        let mut out =
            vec![PathBuf::from("/System/Library/Fonts"), PathBuf::from("/System/Library/Fonts/Supplemental"), PathBuf::from("/Library/Fonts")];
        if let Some(home) = std::env::var_os("HOME") {
            out.push(PathBuf::from(home).join("Library").join("Fonts"));
        }
        out
    } else if cfg!(unix) {
        let mut out = vec![PathBuf::from("/usr/share/fonts"), PathBuf::from("/usr/local/share/fonts")];
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            out.push(home.join(".local/share/fonts"));
            out.push(home.join(".fonts"));
        }
        out
    } else {
        Vec::new()
    }
}

/// Every font file under `dir`, to `depth`. A directory that cannot be opened (permissions, a
/// font root this platform does not have) contributes nothing.
fn walk(dir: &Path, depth: usize, visit: &mut impl FnMut(&Path)) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten().take(MAX_FILES) {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, depth - 1, visit);
        } else if is_font_file(&path) {
            visit(&path);
        }
    }
}

/// A font by extension, or a Windows font stored without one. Anything else is not opened.
fn is_font_file(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => matches!(ext.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc" | "otc"),
        None => false,
    }
}

/// The `(face index, names)` pairs of one file, from its `name` tables alone. A file that is not
/// an sfnt font, or whose tables cannot be read, yields nothing instead of failing.
fn families(path: &Path) -> Vec<(u32, Vec<String>)> {
    let Ok(mut file) = File::open(path) else { return Vec::new() };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return Vec::new() };
    if !(12..=MAX_FONT_BYTES).contains(&len) {
        return Vec::new();
    }
    let header = read_at(&mut file, 0, 12);
    let offsets: Vec<u64> = match header.get(0..4) {
        // A TrueType collection: `ttcf`, version, count, then one offset per face.
        Some(b"ttcf") => {
            let count = be_u32(header.get(8..12)).unwrap_or(0).min(MAX_FACES as u32) as usize;
            let table = read_at(&mut file, 12, count.saturating_mul(4));
            (0..count).filter_map(|i| be_u32(table.get(i.saturating_mul(4)..i.saturating_mul(4).saturating_add(4)))).map(u64::from).collect()
        }
        Some(b"true" | b"OTTO" | b"typ1") | Some(&[0, 1, 0, 0]) => vec![0],
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for (index, offset) in offsets.into_iter().enumerate().take(MAX_FACES) {
        let Some(table) = name_table(&mut file, offset) else { continue };
        let names = family_names(&table);
        if names.is_empty() {
            continue;
        }
        out.push((index as u32, names));
    }
    out
}

/// The `name` table bytes of one face whose header starts at `offset`, or `None`.
///
/// Where a table is looked for is the interesting part. In a TrueType collection a face's directory
/// points at tables that either belong to that face, counted from its own header, or are shared by
/// the whole collection, counted from the start of the file: the `name` table of the Chinese
/// collections Windows ships (`simsun.ttc`, `msyh.ttc`, `msjh.ttc`) is shared, so its offset is
/// absolute. Both readings are tried and the one that holds a plausible `name` table is used,
/// because the two differ by the face's own offset - a handful of bytes that turn a table into
/// nonsense when read from the wrong base. Looking only in the first place, as this file did,
/// listed no Chinese family at all on a Windows machine.
fn name_table(file: &mut File, offset: u64) -> Option<Vec<u8>> {
    let header = read_at(file, offset, 12);
    let num_tables = usize::from(be_u16(header.get(4..6))?);
    if num_tables == 0 || num_tables > MAX_TABLES {
        return None;
    }
    let dir = read_at(file, offset.checked_add(12)?, num_tables.saturating_mul(16));
    for i in 0..num_tables {
        let record = dir.get(i.saturating_mul(16)..i.saturating_mul(16).saturating_add(16))?;
        if record.get(0..4) != Some(&b"name"[..]) {
            continue;
        }
        let at = u64::from(be_u32(record.get(8..12))?);
        let len = u64::from(be_u32(record.get(12..16))?);
        if len == 0 || len > MAX_NAME_TABLE {
            continue;
        }
        let len = usize::try_from(len).ok()?;
        for base in [offset.checked_add(at)?, at] {
            let bytes = read_at(file, base, len);
            if bytes.len() != len || !is_name_table(&bytes) {
                continue;
            }
            return Some(bytes);
        }
    }
    None
}

/// Whether these bytes begin like the `name` table they claim to be: format 0 or 1, at least one
/// record, the records inside the table and the storage after them. A table read from the wrong
/// base starts with bytes of some other structure, and this is what rejects it instead of
/// reporting a family of control characters.
fn is_name_table(table: &[u8]) -> bool {
    let (Some(format), Some(count), Some(strings)) = (be_u16(table.get(0..2)), be_u16(table.get(2..4)), be_u16(table.get(4..6))) else {
        return false;
    };
    format <= 1 && count > 0 && (count as usize).saturating_mul(12).saturating_add(6) <= table.len() && (strings as usize) <= table.len()
}

/// The family names of a `name` table, best-known first: the preferred family (id 16) where the
/// font has one, then the family (id 1), then the PostScript name (id 6), in every language the
/// Unicode records carry. Windows' own dialog shows the localized name, so `宋体` and `SimSun` are
/// both kept, in the order the table lists them.
fn family_names(table: &[u8]) -> Vec<String> {
    let count = usize::from(be_u16(table.get(2..4)).unwrap_or(0));
    let strings = usize::from(be_u16(table.get(4..6)).unwrap_or(0));
    let mut out: Vec<String> = Vec::new();
    // The preferred family (16) and the family (1) are what a font menu shows, in each language the
    // font carries: `SimSun` and `宋体` name one face. The PostScript name (6) is last because that
    // is the word a PDF uses for a font it did not embed.
    for id in [16u16, 1, 6] {
        for i in 0..count {
            let at = i.saturating_mul(12).saturating_add(6);
            let Some(record) = table.get(at..at.saturating_add(12)) else { break };
            let platform = be_u16(record.get(0..2));
            // The Unicode platforms, whose records are UTF-16: 0 (standard UCS2) and 3 (Windows).
            if !matches!(platform, Some(0) | Some(3)) || be_u16(record.get(6..8)) != Some(id) {
                continue;
            }
            let (Some(len), Some(start)) = (be_u16(record.get(8..10)), be_u16(record.get(10..12))) else {
                continue;
            };
            let start = strings.saturating_add(usize::from(start));
            let Some(text) = table.get(start..start.saturating_add(usize::from(len))) else { continue };
            let Some(word) = utf16(text) else { continue };
            if !is_family_name(&word) {
                continue;
            }
            let key = normalize(&word);
            if !out.iter().any(|name| normalize(name) == key) {
                out.push(word);
            }
        }
    }
    out
}

/// A name that can be shown and typed: not empty, short enough to be a family, and holding a
/// letter or a digit. This is the last check that a table read from the wrong place, whose "name"
/// is a handful of control characters, never reaches the list.
fn is_family_name(name: &str) -> bool {
    name.len() <= 128 && name.chars().any(char::is_alphanumeric)
}

/// UTF-16BE without surrogates breaking the string: an unpaired surrogate is skipped rather than
/// panicking, because the bytes come from an arbitrary file.
fn utf16(bytes: &[u8]) -> Option<String> {
    let mut out = String::new();
    let mut units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|p| u16::from_be_bytes(*p)).collect();
    if units.last() == Some(&0) {
        units.pop();
    }
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        if (0xD800..0xDC00).contains(&unit) && i + 1 < units.len() && (0xDC00..0xE000).contains(&units[i + 1]) {
            let ch = char::from_u32(0x1_0000 + ((unit as u32 - 0xD800) << 10) + (units[i + 1] as u32 - 0xDC00));
            if let Some(ch) = ch {
                out.push(ch);
            }
            i += 2;
        } else if (0xD800..0xE000).contains(&unit) {
            i += 1;
        } else if let Some(ch) = char::from_u32(unit as u32) {
            out.push(ch);
            i += 1;
        } else {
            i += 1;
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Exactly `count` bytes from `at`, or as many as there are: a short read means the caller's
/// table is broken and it gets `None` from the length check.
fn read_at(file: &mut File, at: u64, count: usize) -> Vec<u8> {
    use std::io::Seek as _;
    let mut buf = vec![0u8; count];
    if file.seek(std::io::SeekFrom::Start(at)).is_err() {
        return Vec::new();
    }
    match file.read_exact(&mut buf) {
        Ok(()) => buf,
        Err(_) => Vec::new(),
    }
}

fn be_u16(bytes: Option<&[u8]>) -> Option<u16> {
    Some(u16::from_be_bytes(bytes?.get(0..2)?.try_into().ok()?))
}

fn be_u32(bytes: Option<&[u8]>) -> Option<u32> {
    Some(u32::from_be_bytes(bytes?.get(0..4)?.try_into().ok()?))
}

/// The bytes of a file, at most `max`, or `None`: a font path chosen in the interface is still
/// untrusted input, and a collection can be huge.
fn read_bounded(path: &Path, max: u64) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    let file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1)).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= max).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the test fonts put their `name` table: after the twelve-byte header and its one
    /// sixteen-byte directory record.
    const NAME_AT: usize = 12 + 16;

    /// The bytes of a `name` table holding `records`, written as (platform, language, name id,
    /// text) in the order a real font writes them.
    fn name_table_bytes(records: &[(u16, u16, u16, String)]) -> Vec<u8> {
        let mut storage = Vec::new();
        let mut directory = Vec::new();
        for (platform, language, id, text) in records {
            let start = storage.len() as u16;
            for unit in text.encode_utf16() {
                storage.extend(unit.to_be_bytes());
            }
            directory.extend_from_slice(&platform.to_be_bytes());
            directory.extend_from_slice(&(if *platform == 3 { 1u16 } else { 0u16 }).to_be_bytes());
            directory.extend_from_slice(&language.to_be_bytes());
            directory.extend_from_slice(&id.to_be_bytes());
            directory.extend_from_slice(&((storage.len() - start as usize) as u16).to_be_bytes());
            directory.extend_from_slice(&start.to_be_bytes());
        }
        let count = records.len() as u16;
        let mut table: Vec<u8> = Vec::new();
        table.extend([0u8, 0]);
        table.extend(count.to_be_bytes());
        table.extend((6u16.saturating_add(count.saturating_mul(12))).to_be_bytes());
        table.extend_from_slice(&directory);
        table.extend(storage);
        table
    }

    /// A one-face sfnt whose `name` table holds `records`.
    fn font_with(records: &[(u16, u16, u16, String)]) -> Vec<u8> {
        let table = name_table_bytes(records);
        let mut out = Vec::new();
        out.extend([0u8, 1, 0, 0]);
        out.extend(1u16.to_be_bytes());
        // searchRange, entrySelector and rangeShift: the sfnt header is twelve bytes.
        out.extend([0, 0, 0, 0, 0, 0]);
        out.extend(b"name");
        out.extend([0, 0, 0, 0]);
        out.extend((NAME_AT as u32).to_be_bytes());
        out.extend((table.len() as u32).to_be_bytes());
        out.extend(table);
        out
    }

    /// A one-face sfnt with a `name` table holding `family` as both id 1 and, when asked, id 16.
    fn font_bytes(family: &str, with_preferred: bool, utf16_name: bool) -> Vec<u8> {
        let mut records: Vec<(u16, u16, u16, String)> = vec![(3, 0x409, 1, family.to_owned())];
        if with_preferred {
            records.push((3, 0x409, 16, format!("{family} Display")));
        }
        if utf16_name {
            records.push((0, 0, 1, family.to_owned()));
        }
        font_with(&records)
    }

    /// A TrueType collection of `faces`. With `shared` each face's directory counts its `name`
    /// table from the start of the file, which is how the Chinese collections Windows ships
    /// (`simsun.ttc`, `msyh.ttc`) store the table the whole collection shares; without it the
    /// offset is from the face's own header.
    fn collection(faces: &[Vec<u8>], shared: bool) -> Vec<u8> {
        // The collection header: tag, version, face count, then one offset per face.
        let head = 12 + 4 * faces.len();
        let mut offsets = Vec::new();
        let mut at = head;
        for face in faces {
            offsets.push(at);
            at += face.len();
        }
        let mut out = Vec::new();
        out.extend(b"ttcf");
        out.extend(0x0002_0000u32.to_be_bytes());
        out.extend((faces.len() as u32).to_be_bytes());
        for offset in &offsets {
            out.extend((*offset as u32).to_be_bytes());
        }
        for (face, at) in faces.iter().zip(&offsets) {
            let mut face = face.clone();
            if shared {
                // The face's one directory record, eight bytes into which its table offset lives.
                face[12 + 8..12 + 12].copy_from_slice(&((*at + NAME_AT) as u32).to_be_bytes());
            }
            out.extend(face);
        }
        out
    }

    /// The family a broken, truncated or non-font file yields is nothing at all, never a panic.
    #[test]
    fn a_broken_font_file_yields_no_names() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-installed-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let junk = dir.join("junk.ttf");
        std::fs::write(&junk, b"not a font at all, not even close").unwrap();
        assert!(families(&junk).is_empty());
        let short = dir.join("short.ttf");
        std::fs::write(&short, [0u8; 8]).unwrap();
        assert!(families(&short).is_empty());
        // A header that claims more tables than a font can have is refused whole.
        let hostile = dir.join("hostile.ttf");
        let mut bytes = font_bytes("Hostile", false, false);
        bytes[4..6].copy_from_slice(&60_000u16.to_be_bytes());
        std::fs::write(&hostile, bytes).unwrap();
        assert!(families(&hostile).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The names read out of a real table layout: the preferred family first, then the family it is
    /// also known as, and only Unicode records.
    #[test]
    fn families_reads_the_name_table_and_prefers_id_16() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-installed-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let plain = dir.join("plain.ttf");
        std::fs::write(&plain, font_bytes("Song Body", false, false)).unwrap();
        let names: Vec<Vec<String>> = families(&plain).into_iter().map(|(_, n)| n).collect();
        assert_eq!(names, vec![vec!["Song Body".to_owned()]], "one face, its family id 1");

        let preferred = dir.join("preferred.ttf");
        std::fs::write(&preferred, font_bytes("Song Body", true, false)).unwrap();
        let names: Vec<Vec<String>> = families(&preferred).into_iter().map(|(_, n)| n).collect();
        assert_eq!(
            names,
            vec![vec!["Song Body Display".to_owned(), "Song Body".to_owned()]],
            "the preferred family leads, the plain one still answers"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A family is listed once and answers to everything its table calls it in: the localized name
    /// Windows' own dialog shows, the English one, and the PostScript name a PDF writes.
    #[test]
    fn every_name_of_one_face_is_a_way_to_find_it() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-installed-aliases-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("song.ttc");
        std::fs::write(&file, font_with(&[(3, 0x409, 1, "SimSun".to_owned()), (3, 0x804, 1, "宋体".to_owned()), (3, 0x409, 6, "SimSun".to_owned())]))
            .unwrap();
        let names = families(&file).into_iter().map(|(_, n)| n).collect::<Vec<_>>();
        assert_eq!(names, vec![vec!["SimSun".to_owned(), "宋体".to_owned()]], "the PostScript name is the family it already has");

        // On this machine, the real thing: a PDF that names 宋体 without embedding it is drawn with
        // the collection that carries both names, not with the extension-only `SimSun-ExtB`.
        #[cfg(windows)]
        {
            let real = std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts").join("simsun.ttc")).is_some_and(|p| p.is_file());
            if real {
                for asked in ["SimSun", "宋体", "simsun"] {
                    let found = find(asked).unwrap_or_else(|| panic!("{asked} finds no installed family"));
                    assert_eq!(
                        (found.path.file_name().map(|n| n.to_string_lossy().to_string()), found.index),
                        (Some("simsun.ttc".to_owned()), 0),
                        "{asked} must be the collection, not an extension face"
                    );
                    assert!(found.names.iter().any(|n| normalize(n) == normalize("SimSun")), "{asked}: {found:?}");
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A collection is listed face by face, and its shared `name` table is found whichever way its
    /// directory counts the offset. Windows' `simsun.ttc` and `msyh.ttc` are version 2 collections
    /// that count from the start of the file; reading only from the face's own header, as this file
    /// once did, listed no Chinese family at all and showed the rest as control characters.
    #[test]
    fn a_collection_is_read_face_by_face_and_a_shared_name_table_whichever_way_its_offset_counts() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-installed-collection-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let faces = [font_bytes("Song Body", false, false), font_bytes("Song Head", false, false)];
        for shared in [false, true] {
            let file = dir.join(format!("{}-faces.ttc", if shared { "shared" } else { "face" }));
            std::fs::write(&file, collection(&faces, shared)).unwrap();
            let names = families(&file);
            assert_eq!(names.len(), 2, "{}: both faces of the collection", file.display());
            assert_eq!(names.first().map(|(_, n)| n.as_slice()), Some(["Song Body".to_owned()].as_slice()), "{}: face 0", file.display());
            assert_eq!(
                names.get(1).map(|(index, n)| (*index, n.as_slice())),
                Some((1u32, ["Song Head".to_owned()].as_slice())),
                "{}: face 1",
                file.display()
            );
        }
        // A `name` table that is not there, or is not one, names nothing: a file cut off before the
        // table, and a directory that points at the header instead of at a table.
        let truncated = dir.join("truncated.ttf");
        let bytes = font_bytes("Song Body", false, false);
        std::fs::write(&truncated, &bytes[..bytes.len() - 20]).unwrap();
        assert!(families(&truncated).is_empty(), "a truncated name table names nothing");
        let misdirected = dir.join("misdirected.ttf");
        let mut bytes = font_bytes("Song Body", false, false);
        bytes[20..24].copy_from_slice(&4u32.to_be_bytes());
        std::fs::write(&misdirected, &bytes).unwrap();
        assert!(families(&misdirected).is_empty(), "a table offset into the header is not a name table");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A name written in UTF-16 (what Windows fonts carry, including `宋体`) decodes; an unpaired
    /// surrogate is dropped instead of breaking the string.
    #[test]
    fn utf16_names_decode() {
        assert_eq!(utf16(&"宋体".encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<_>>()).as_deref(), Some("宋体"));
        assert_eq!(utf16(&[0xD8, 0x00, 0x00, 0x41]), Some("A".to_owned()), "a lone high surrogate is skipped");
        assert_eq!(utf16(&[]), None);
    }

    /// Matching ignores case, spaces, hyphens and underscores, and never invents a font.
    #[test]
    fn normalize_folds_the_way_names_are_written() {
        assert_eq!(normalize("MS Mincho"), normalize("ms-mincho"));
        assert_eq!(normalize("PingFang_SC"), "pingfangsc");
        assert_eq!(normalize("  "), "");
    }

    /// The list is a machine fact, so the test only asks that it is self-consistent, that an empty
    /// name is refused before any of it is read, and that nothing a mis-read table turned into
    /// control characters is offered as a family name.
    #[test]
    fn an_empty_or_bogus_name_is_not_a_font() {
        assert!(find("").is_none());
        assert!(find("   ").is_none());
        assert!(find("PdfCraftNoSuchFontAtAll918273645").is_none());
        for font in list() {
            assert!(!font.family.is_empty(), "{font:?}");
            assert_eq!(font.names.first(), Some(&font.family), "the name shown is the first name the face answers to: {font:?}");
            assert!(font.names.iter().all(|n| is_family_name(n)), "{font:?} is not a family name");
            assert!(is_font_file(&font.path) || font.path.extension().is_none(), "listed {} is not a font file", font.path.display());
        }
        // The Chinese families a Windows machine is asked for are in the list at all: they live in
        // the collections whose shared `name` table this file once read from the wrong base.
        #[cfg(windows)]
        {
            let real = std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).is_some_and(|d| d.join("simsun.ttc").is_file());
            if real {
                let names: Vec<String> =
                    list().into_iter().filter(|f| f.path.file_name().is_some_and(|n| n == "simsun.ttc")).flat_map(|f| f.names).collect();
                assert!(names.iter().any(|n| normalize(n) == normalize("SimSun")), "simsun.ttc is listed as {names:?}");
                assert!(find("宋体").is_some(), "the localized name of 宋体 finds the installed family");
            }
        }
    }
}
