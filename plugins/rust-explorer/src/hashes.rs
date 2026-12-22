//! rust-explorer: the checksums of the Checksum window. Every algorithm is fed the file in one pass, in blocks; the digests of
//! the RustCrypto crates sit behind `DynDigest`, the small ones (CRC, Adler-32), ED2K and TTH are wrapped here. Pure: no
//! window code, so the tests below run anywhere.
use sha2::{Digest, digest::DynDigest};
use std::{
    io::Read,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Algo {
    Adler32,
    Crc32,
    Crc64,
    Ed2k,
    Gost,
    Keccak224,
    Keccak256,
    Keccak384,
    Keccak512,
    Md2,
    Md4,
    Md5,
    Ripemd128,
    Ripemd160,
    Ripemd256,
    Ripemd320,
    Sha1,
    Sha256,
    Sha256Base64,
    Sha384,
    Sha512,
    Sha3_224,
    Sha3_256,
    Sha3_384,
    Sha3_512,
    Tth,
    Tiger,
    Whirlpool,
}

/// Every algorithm, in the order the window lists them (down the columns).
pub const ALL: [Algo; 28] = [
    Algo::Adler32, Algo::Crc32, Algo::Crc64, Algo::Ed2k, Algo::Gost, Algo::Keccak224, Algo::Keccak256, Algo::Keccak384,
    Algo::Keccak512, Algo::Md2, Algo::Md4, Algo::Md5, Algo::Ripemd128, Algo::Ripemd160, Algo::Ripemd256, Algo::Ripemd320,
    Algo::Sha1, Algo::Sha256, Algo::Sha256Base64, Algo::Sha384, Algo::Sha512, Algo::Sha3_224, Algo::Sha3_256, Algo::Sha3_384,
    Algo::Sha3_512, Algo::Tth, Algo::Tiger, Algo::Whirlpool,
];

/// What is ticked when nothing was chosen yet.
pub const DEFAULT: [Algo; 4] = [Algo::Crc32, Algo::Md5, Algo::Sha1, Algo::Sha256];

impl Algo {
    pub fn name(self) -> &'static str {
        match self {
            Algo::Adler32 => "Adler32",
            Algo::Crc32 => "CRC32",
            Algo::Crc64 => "CRC64",
            Algo::Ed2k => "ED2K",
            Algo::Gost => "GOST",
            Algo::Keccak224 => "Keccak-224",
            Algo::Keccak256 => "Keccak-256",
            Algo::Keccak384 => "Keccak-384",
            Algo::Keccak512 => "Keccak-512",
            Algo::Md2 => "MD2",
            Algo::Md4 => "MD4",
            Algo::Md5 => "MD5",
            Algo::Ripemd128 => "RIPEMD-128",
            Algo::Ripemd160 => "RIPEMD-160",
            Algo::Ripemd256 => "RIPEMD-256",
            Algo::Ripemd320 => "RIPEMD-320",
            Algo::Sha1 => "SHA-1",
            Algo::Sha256 => "SHA-256",
            Algo::Sha256Base64 => "SHA-256 Base64",
            Algo::Sha384 => "SHA-384",
            Algo::Sha512 => "SHA-512",
            Algo::Sha3_224 => "SHA3-224",
            Algo::Sha3_256 => "SHA3-256",
            Algo::Sha3_384 => "SHA3-384",
            Algo::Sha3_512 => "SHA3-512",
            Algo::Tth => "TTH",
            Algo::Tiger => "Tiger",
            Algo::Whirlpool => "Whirlpool",
        }
    }

    pub fn from_name(s: &str) -> Option<Algo> {
        ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(s.trim()))
    }
}

/// The saved choice: one algorithm name per line. Unknown names are skipped; nothing usable gives the defaults. The result
/// keeps the order of `ALL`.
pub fn parse_choice(text: &str) -> Vec<Algo> {
    let chosen: Vec<Algo> = text.lines().filter_map(Algo::from_name).collect();
    let v: Vec<Algo> = ALL.into_iter().filter(|a| chosen.contains(a)).collect();
    if v.is_empty() { DEFAULT.to_vec() } else { v }
}

pub fn choice_text(sel: &[Algo]) -> String {
    sel.iter().map(|a| format!("{}\n", a.name())).collect()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() { out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char); } else { out.push('='); }
        }
    }
    out
}

fn base32(b: &[u8]) -> String {
    const A: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let (mut out, mut acc, mut bits) = (String::new(), 0u32, 0u32);
    for &x in b {
        acc = acc << 8 | x as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(A[(acc >> bits & 31) as usize] as char);
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(A[(acc << (5 - bits) & 31) as usize] as char);
    }
    out
}

/// eMule's ED2K: the MD4 of the file when it is one chunk of 9 728 000 bytes or less, else the MD4 of the chunks' MD4s (an
/// exact multiple of the chunk size ends with the MD4 of an empty chunk, as eMule does it).
struct Ed2k {
    cur: md4::Md4,
    filled: usize,
    parts: Vec<u8>,
}

const ED2K_CHUNK: usize = 9_728_000;

impl Ed2k {
    fn new() -> Self {
        Ed2k { cur: <md4::Md4 as Digest>::new(), filled: 0, parts: Vec::new() }
    }
    fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let take = data.len().min(ED2K_CHUNK - self.filled);
            Digest::update(&mut self.cur, &data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled == ED2K_CHUNK {
                self.parts.extend_from_slice(&Digest::finalize_reset(&mut self.cur));
                self.filled = 0;
            }
        }
    }
    fn finish(mut self) -> String {
        let last = Digest::finalize_reset(&mut self.cur);
        if self.parts.is_empty() {
            return hex(&last);
        }
        self.parts.extend_from_slice(&last);
        hex(&<md4::Md4 as Digest>::digest(&self.parts))
    }
}

/// The Tiger tree hash of Direct Connect: Tiger of 0x00 + a 1024-byte block at the leaves, 0x01 + both children above, an odd
/// node moves up as it is; written in base 32.
struct Tth {
    block: tiger::Tiger,
    filled: usize,
    leaves: Vec<[u8; 24]>,
}

const TTH_BLOCK: usize = 1024;

fn leaf() -> tiger::Tiger {
    let mut h = <tiger::Tiger as Digest>::new();
    Digest::update(&mut h, [0u8]);
    h
}

fn node24(h: tiger::Tiger) -> [u8; 24] {
    let mut o = [0u8; 24];
    o.copy_from_slice(&Digest::finalize(h));
    o
}

impl Tth {
    fn new() -> Self {
        Tth { block: leaf(), filled: 0, leaves: Vec::new() }
    }
    fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            let take = data.len().min(TTH_BLOCK - self.filled);
            Digest::update(&mut self.block, &data[..take]);
            self.filled += take;
            data = &data[take..];
            if self.filled == TTH_BLOCK {
                let done = std::mem::replace(&mut self.block, leaf());
                self.leaves.push(node24(done));
                self.filled = 0;
            }
        }
    }
    fn finish(mut self) -> String {
        if self.filled > 0 || self.leaves.is_empty() {
            self.leaves.push(node24(self.block));
        }
        let mut level = self.leaves;
        while level.len() > 1 {
            let mut next = Vec::with_capacity(level.len().div_ceil(2));
            for pair in level.chunks(2) {
                match pair {
                    [l, r] => {
                        let mut h = <tiger::Tiger as Digest>::new();
                        Digest::update(&mut h, [1u8]);
                        Digest::update(&mut h, l);
                        Digest::update(&mut h, r);
                        next.push(node24(h));
                    }
                    [one] => next.push(*one),
                    _ => {}
                }
            }
            level = next;
        }
        base32(&level[0])
    }
}

enum Engine {
    Dig(Box<dyn DynDigest>),
    Sha256Base64(Box<dyn DynDigest>),
    Crc32(crc::Digest<'static, u32>),
    Crc64(crc::Digest<'static, u64>),
    Adler(adler2::Adler32),
    Ed2k(Box<Ed2k>),
    Tth(Box<Tth>),
}

static CRC32: crc::Crc<u32> = crc::Crc::<u32>::new(&crc::CRC_32_ISO_HDLC);
static CRC64: crc::Crc<u64> = crc::Crc::<u64>::new(&crc::CRC_64_XZ);

fn dig<D: DynDigest + Default + 'static>() -> Engine {
    Engine::Dig(Box::<D>::default())
}

impl Engine {
    fn new(a: Algo) -> Engine {
        match a {
            Algo::Adler32 => Engine::Adler(adler2::Adler32::new()),
            Algo::Crc32 => Engine::Crc32(CRC32.digest()),
            Algo::Crc64 => Engine::Crc64(CRC64.digest()),
            Algo::Ed2k => Engine::Ed2k(Box::new(Ed2k::new())),
            Algo::Gost => dig::<gost94::Gost94CryptoPro>(),
            Algo::Keccak224 => dig::<sha3::Keccak224>(),
            Algo::Keccak256 => dig::<sha3::Keccak256>(),
            Algo::Keccak384 => dig::<sha3::Keccak384>(),
            Algo::Keccak512 => dig::<sha3::Keccak512>(),
            Algo::Md2 => dig::<md2::Md2>(),
            Algo::Md4 => dig::<md4::Md4>(),
            Algo::Md5 => dig::<md5::Md5>(),
            Algo::Ripemd128 => dig::<ripemd::Ripemd128>(),
            Algo::Ripemd160 => dig::<ripemd::Ripemd160>(),
            Algo::Ripemd256 => dig::<ripemd::Ripemd256>(),
            Algo::Ripemd320 => dig::<ripemd::Ripemd320>(),
            Algo::Sha1 => dig::<sha1::Sha1>(),
            Algo::Sha256 => dig::<sha2::Sha256>(),
            Algo::Sha256Base64 => Engine::Sha256Base64(Box::<sha2::Sha256>::default()),
            Algo::Sha384 => dig::<sha2::Sha384>(),
            Algo::Sha512 => dig::<sha2::Sha512>(),
            Algo::Sha3_224 => dig::<sha3::Sha3_224>(),
            Algo::Sha3_256 => dig::<sha3::Sha3_256>(),
            Algo::Sha3_384 => dig::<sha3::Sha3_384>(),
            Algo::Sha3_512 => dig::<sha3::Sha3_512>(),
            Algo::Tth => Engine::Tth(Box::new(Tth::new())),
            Algo::Tiger => dig::<tiger::Tiger>(),
            Algo::Whirlpool => dig::<whirlpool::Whirlpool>(),
        }
    }

    fn update(&mut self, data: &[u8]) {
        match self {
            Engine::Dig(d) | Engine::Sha256Base64(d) => d.update(data),
            Engine::Crc32(d) => d.update(data),
            Engine::Crc64(d) => d.update(data),
            Engine::Adler(d) => d.write_slice(data),
            Engine::Ed2k(d) => d.update(data),
            Engine::Tth(d) => d.update(data),
        }
    }

    fn finish(self) -> String {
        match self {
            Engine::Dig(mut d) => hex(&d.finalize_reset()),
            Engine::Sha256Base64(mut d) => base64(&d.finalize_reset()),
            Engine::Crc32(d) => format!("{:08x}", d.finalize()),
            Engine::Crc64(d) => format!("{:016x}", d.finalize()),
            Engine::Adler(d) => format!("{:08x}", d.checksum()),
            Engine::Ed2k(d) => d.finish(),
            Engine::Tth(d) => d.finish(),
        }
    }
}

/// The algorithms whose answer is `typed` (a value pasted from another source): white space is ignored and hex may be in any
/// case; the Base64 answer must match exactly.
pub fn matching(results: &[(Algo, String)], typed: &str) -> Vec<Algo> {
    let t: String = typed.chars().filter(|c| !c.is_whitespace()).collect();
    if t.is_empty() {
        return vec![];
    }
    results.iter().filter(|(a, s)| if *a == Algo::Sha256Base64 { *s == t } else { s.eq_ignore_ascii_case(&t) }).map(|r| r.0).collect()
}

/// The checksums of `algos` of the file, read once. `progress(done, total)` is called after each block; setting `cancel` ends
/// the read with an error.
pub fn compute(path: &Path, algos: &[Algo], cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<Vec<(Algo, String)>, String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut engines: Vec<(Algo, Engine)> = algos.iter().map(|&a| (a, Engine::new(a))).collect();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        for (_, e) in &mut engines {
            e.update(&buf[..n]);
        }
        done += n as u64;
        progress(done, total);
    }
    Ok(engines.into_iter().map(|(a, e)| (a, e.finish())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `data` in two pieces, as the file loop would split it.
    fn of(a: Algo, data: &[u8]) -> String {
        let mut e = Engine::new(a);
        let mid = data.len() / 2;
        e.update(&data[..mid]);
        e.update(&data[mid..]);
        e.finish()
    }

    #[test]
    fn the_four_defaults_match_their_known_answers() {
        assert_eq!(of(Algo::Md5, b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(of(Algo::Sha1, b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(of(Algo::Sha256, b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(of(Algo::Crc32, b"123456789"), "cbf43926");
    }

    #[test]
    fn the_other_known_answers() {
        assert_eq!(of(Algo::Adler32, b"123456789"), "091e01de");
        assert_eq!(of(Algo::Crc64, b"123456789"), "995dc9bbdf1939fa");
        assert_eq!(of(Algo::Md4, b"abc"), "a448017aaf21d8525fc10ae87aa6729d");
        assert_eq!(of(Algo::Md2, b""), "8350e5a3e24c153df2275c9f80692773");
        assert_eq!(of(Algo::Ripemd160, b"abc"), "8eb208f7e05d987a9b044a8e98c6b087f15a0bfc");
        assert_eq!(of(Algo::Sha3_256, b""), "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a");
        assert_eq!(of(Algo::Keccak256, b""), "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470");
        assert!(of(Algo::Sha512, b"abc").starts_with("ddaf35a193617abacc417349ae204131"));
        assert_eq!(of(Algo::Tiger, b""), "3293ac630c13f0245f92bbb1766e16167a4e58492dde73f3");
        assert_eq!(of(Algo::Ed2k, b""), "31d6cfe0d16ae931b73c59d7e0c089c0");
        assert_eq!(of(Algo::Tth, b""), "LWPNACQDBZRYXW3VHJVCJ64QBZNGHOHHHZWCLNQ");
    }

    #[test]
    fn base64_and_base32_pad_and_wrap_like_the_standards() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
        assert_eq!(of(Algo::Sha256Base64, b"abc"), "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=");
    }

    #[test]
    fn long_inputs_cross_the_ed2k_and_tth_block_edges_without_changing_the_answer() {
        let data: Vec<u8> = (0..3000u32).map(|i| (i % 251) as u8).collect();
        for a in [Algo::Tth, Algo::Ed2k, Algo::Sha1] {
            let whole = of(a, &data);
            let mut e = Engine::new(a);
            for piece in data.chunks(7) {
                e.update(piece);
            }
            assert_eq!(e.finish(), whole, "{}", a.name());
        }
    }

    #[test]
    fn the_choice_file_round_trips_in_the_windows_order_and_falls_back_to_the_defaults() {
        assert_eq!(parse_choice(""), DEFAULT.to_vec());
        assert_eq!(parse_choice("nonsense\n"), DEFAULT.to_vec());
        let sel = [Algo::Tiger, Algo::Md5, Algo::Sha256Base64];
        assert_eq!(parse_choice(&choice_text(&sel)), vec![Algo::Md5, Algo::Sha256Base64, Algo::Tiger]);
        assert!(ALL.iter().all(|&a| Algo::from_name(a.name()) == Some(a)));
    }

    #[test]
    fn a_pasted_value_is_matched_without_regard_to_case_or_spaces() {
        let r = vec![(Algo::Md5, "900150983cd24fb0d6963f7d28e17f72".to_string()), (Algo::Sha256Base64, "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0=".to_string())];
        assert_eq!(matching(&r, " 90015098 3CD24FB0D6963F7D28E17F72
"), vec![Algo::Md5]);
        assert_eq!(matching(&r, "ungWv48Bz+pBQUDeXa4iI7ADYaOWF3qctBD/YfIAFa0="), vec![Algo::Sha256Base64]);
        assert!(matching(&r, "UNGWV48BZ+PBQUDEXA4II7ADYAOWF3QCTBD/YFIAFA0=").is_empty());
        assert!(matching(&r, "").is_empty() && matching(&r, "deadbeef").is_empty());
    }

    #[test]
    fn a_file_is_hashed_in_one_pass_and_can_be_cancelled() {
        let p = std::env::temp_dir().join(format!("rx-checksum-{}.bin", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let mut seen = vec![];
        let r = compute(&p, &[Algo::Md5, Algo::Crc32], &AtomicBool::new(false), &mut |d, t| seen.push((d, t))).unwrap();
        assert_eq!(r, vec![(Algo::Md5, "900150983cd24fb0d6963f7d28e17f72".to_string()), (Algo::Crc32, "352441c2".to_string())]);
        assert_eq!(seen, vec![(3, 3)]);
        assert!(compute(&p, &[Algo::Md5], &AtomicBool::new(true), &mut |_, _| {}).is_err());
        std::fs::remove_file(&p).unwrap();
        assert!(compute(&p, &[Algo::Md5], &AtomicBool::new(false), &mut |_, _| {}).is_err());
    }
}
