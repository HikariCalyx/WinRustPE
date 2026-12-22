//! rust-explorer: the checksums a file's own neighbours promise. Next to `name.iso` the Checksum window looks for `name.iso.sha256`
//! (also `.md5`, `.sha1`, `.sha384`, `.sha512`, `.sfv`, `.crc`; the same names without the file's extension too) and for the usual
//! lists in its folder (`CHECKSUM`, `SHA256SUMS`, `md5sum.txt` …). Understood: `hash  name` and `hash *name` (GNU), `SHA256 (name) =
//! hash` (BSD, FreeBSD's CHECKSUM), `name CRC32` (SFV) and a bare hash in a file of its own. Pure but for the folder reading.
use super::hashes::Algo;
use std::path::{Path, PathBuf};

/// A checksum a neighbouring file gives for the file, and where it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    pub algo: Algo,
    pub value: String, // lower case
    pub source: String, // the file's name
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// The algorithm a list can only mean by the length of a hex value (a 32-digit one is MD5, not MD4 or MD2).
fn algo_of_len(n: usize) -> Option<Algo> {
    match n {
        8 => Some(Algo::Crc32),
        32 => Some(Algo::Md5),
        40 => Some(Algo::Sha1),
        64 => Some(Algo::Sha256),
        96 => Some(Algo::Sha384),
        128 => Some(Algo::Sha512),
        _ => None,
    }
}

fn hex_len(a: Algo) -> Option<usize> {
    match a {
        Algo::Crc32 => Some(8),
        Algo::Md5 => Some(32),
        Algo::Sha1 => Some(40),
        Algo::Sha256 => Some(64),
        Algo::Sha384 => Some(96),
        Algo::Sha512 => Some(128),
        _ => None,
    }
}

/// "SHA256", "SHA-256", "sha256sum", "md5", "CRC32", "sfv" …
fn algo_of_tag(tag: &str) -> Option<Algo> {
    let t: String = tag.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
    match t.trim_end_matches("sums").trim_end_matches("sum") {
        "md5" => Some(Algo::Md5),
        "sha1" => Some(Algo::Sha1),
        "sha256" => Some(Algo::Sha256),
        "sha384" => Some(Algo::Sha384),
        "sha512" => Some(Algo::Sha512),
        "crc32" | "crc" | "sfv" => Some(Algo::Crc32),
        _ => None,
    }
}

/// The algorithm of a value: the list's own hint when its length fits, else what the length says.
fn pick(hint: Option<Algo>, value: &str) -> Option<Algo> {
    hint.filter(|h| hex_len(*h) == Some(value.len())).or_else(|| algo_of_len(value.len()))
}

/// Whether a name in a list (a path, a leading `*` for binary mode) is `file_name`.
fn same_file(listed: &str, file_name: &str) -> bool {
    let l = listed.trim().trim_start_matches('*').replace('\\', "/");
    l.rsplit('/').next().is_some_and(|n| n.eq_ignore_ascii_case(file_name))
}

/// `SHA256 (name) = hash`.
fn bsd(l: &str) -> Option<(Algo, &str, &str)> {
    let open = l.find(" (")?;
    let close = l.rfind(") = ")?;
    if close < open + 2 {
        return None;
    }
    Some((algo_of_tag(&l[..open])?, &l[open + 2..close], l[close + 4..].trim()))
}

/// The checksums `text` lists for `file_name`. `hint` is what the list's own name says it holds; `bare_ok`: a line with nothing but a
/// hash counts (a file of its own for this file).
pub fn parse_sums(text: &str, file_name: &str, hint: Option<Algo>, bare_ok: bool) -> Vec<(Algo, String)> {
    let mut out = vec![];
    for line in text.lines() {
        let l = line.trim().trim_start_matches('\u{FEFF}');
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        let found = if let Some((tag, name, value)) = bsd(l) {
            (is_hex(value) && same_file(name, file_name)).then(|| (pick(Some(tag), value), value))
        } else if bare_ok && is_hex(l) {
            Some((pick(hint, l), l))
        } else if let Some((h, rest)) = l.split_once(char::is_whitespace).filter(|(h, _)| is_hex(h)) {
            same_file(rest, file_name).then(|| (pick(hint, h), h))
        } else if let Some((rest, h)) = l.rsplit_once(char::is_whitespace).filter(|(_, h)| h.len() == 8 && is_hex(h)) {
            same_file(rest, file_name).then_some((Some(Algo::Crc32), h)) // SFV: the name first
        } else {
            None
        };
        if let Some((Some(a), v)) = found {
            let v = v.to_ascii_lowercase();
            if !out.contains(&(a, v.clone())) { out.push((a, v)); }
        }
    }
    out
}

const EXTS: [&str; 7] = ["md5", "sha1", "sha256", "sha384", "sha512", "sfv", "crc"];
const LISTS: [&str; 16] = [
    "checksum", "checksums", "checksum.txt", "checksums.txt", "sha256sums", "sha256sum", "sha256sums.txt", "sha256sum.txt", "sha1sums",
    "sha1sums.txt", "sha512sums", "sha512sums.txt", "sha384sums", "md5sums", "md5sums.txt", "md5sum.txt",
];

/// The neighbouring files to read: (path, what the name says it holds, a bare hash counts).
pub fn candidates(file: &Path) -> Vec<(PathBuf, Option<Algo>, bool)> {
    let mut v = vec![];
    for ext in EXTS {
        let mut full = file.as_os_str().to_os_string();
        full.push(".");
        full.push(ext);
        for p in [PathBuf::from(full), file.with_extension(ext)] {
            if p != file && p.is_file() && !v.iter().any(|c: &(PathBuf, _, _)| c.0 == p) {
                v.push((p, algo_of_tag(ext), true));
            }
        }
    }
    if let Some(dir) = file.parent() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if LISTS.contains(&name.as_str()) && e.path().is_file() && !v.iter().any(|c| c.0 == e.path()) {
                v.push((e.path(), algo_of_tag(name.trim_end_matches(".txt")), false));
            }
        }
    }
    v
}

/// What the neighbouring checksum files promise for `file`. Lists over 1 MB are not read.
pub fn find_expected(file: &Path) -> Vec<Expected> {
    let Some(name) = file.file_name().map(|n| n.to_string_lossy().into_owned()) else { return vec![] };
    let mut out = vec![];
    for (p, hint, bare) in candidates(file) {
        if p.metadata().is_ok_and(|m| m.len() > 1 << 20) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&p) else { continue };
        let source = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        for (algo, value) in parse_sums(&String::from_utf8_lossy(&bytes), &name, hint, bare) {
            out.push(Expected { algo, value, source: source.clone() });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const MD5: &str = "900150983cd24fb0d6963f7d28e17f72";
    const SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn gnu_bsd_sfv_and_bare_lines_are_read() {
        let gnu = format!("# sums\n{SHA256}  a b.iso\n{MD5} *other.iso\n");
        assert_eq!(parse_sums(&gnu, "a b.iso", Some(Algo::Sha256), false), vec![(Algo::Sha256, SHA256.to_string())]);
        assert_eq!(parse_sums(&gnu, "OTHER.ISO", None, false), vec![(Algo::Md5, MD5.to_string())]);
        let bsd = format!("SHA256 (x.img) = {}\nMD5 (x.img) = {MD5}\nSHA256 (y.img) = {SHA256}\n", SHA256.to_uppercase());
        assert_eq!(parse_sums(&bsd, "x.img", None, false), vec![(Algo::Sha256, SHA256.to_string()), (Algo::Md5, MD5.to_string())]);
        assert_eq!(parse_sums("; made by x\nfolder\\x.bin CBF43926\n", "x.bin", None, false), vec![(Algo::Crc32, "cbf43926".to_string())]);
        assert_eq!(parse_sums(&format!("{SHA256}\n"), "whatever.iso", Some(Algo::Sha256), true), vec![(Algo::Sha256, SHA256.to_string())]);
    }

    #[test]
    fn other_files_junk_and_bare_hashes_in_a_list_are_left_out() {
        let list = format!("{SHA256}  other.iso\nnot a checksum line\n{MD5}\n12345 x.iso\n");
        assert!(parse_sums(&list, "x.iso", None, false).is_empty());
        assert!(parse_sums("SHA256 (x.iso) = nothex\n", "x.iso", None, false).is_empty());
        // a hint that does not fit the length gives way to the length
        assert_eq!(parse_sums(MD5, "x", Some(Algo::Sha256), true), vec![(Algo::Md5, MD5.to_string())]);
    }

    #[test]
    fn neighbours_of_a_file_are_found_and_read() {
        let d = std::env::temp_dir().join(format!("rx-sums-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("disk.iso"), b"abc").unwrap();
        std::fs::write(d.join("disk.iso.sha256"), format!("{SHA256}\n")).unwrap();
        std::fs::write(d.join("CHECKSUM"), format!("MD5 (disk.iso) = {MD5}\nMD5 (more.iso) = {MD5}\n")).unwrap();
        let mut got = find_expected(&d.join("disk.iso"));
        got.sort_by_key(|e| e.source.clone());
        std::fs::remove_dir_all(&d).unwrap();
        let e = |algo, value: &str, source: &str| Expected { algo, value: value.into(), source: source.into() };
        assert_eq!(got, vec![e(Algo::Md5, MD5, "CHECKSUM"), e(Algo::Sha256, SHA256, "disk.iso.sha256")]);
    }
}
