//! What a folder's file names say about it, as one number for the last head of the model.
//!
//! The scan already reads these names, two levels down, for its counts. A linear layer over
//! hashed pieces of them keeps what they say in 4 KB. Nothing leaves the process: the names
//! go in and one number comes out. Kept in lockstep with the trainer's `names.py`.

use std::collections::{BTreeMap, HashSet};

use super::model::{read_f32, read_u32};

/// Places the pieces are hashed into. A layer may hold fewer weights and fold them.
const PLACES: u32 = 1 << 15;

#[derive(Debug, Clone)]
pub struct NamesLayer {
    pub weights: Vec<i8>,
    pub scale: f32,
    pub bias: f32,
}

// ---- hashing
const fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}
static CRC: [u32; 256] = crc_table();

struct Crc(u32);
impl Crc {
    fn new() -> Self {
        Crc(!0)
    }
    fn add(mut self, s: &str) -> Self {
        for b in s.bytes() {
            self.0 = CRC[((self.0 ^ b as u32) & 0xFF) as usize] ^ (self.0 >> 8);
        }
        self
    }
    fn place(self) -> u32 {
        !self.0 % PLACES
    }
}

// ---- names
/// Lower case, with every number and every long id turned into `#`.
fn shape(path: &str) -> String {
    let low = path
        .to_lowercase()
        .replace("<steamid>", "#")
        .replace("<user>", "u");
    let mut hexed = String::with_capacity(low.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.len() >= 8 {
            out.push('#');
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in low.chars() {
        if matches!(c, '0'..='9' | 'a'..='f') {
            run.push(c);
        } else {
            flush(&mut run, &mut hexed);
            hexed.push(c);
        }
    }
    flush(&mut run, &mut hexed);
    let mut out = String::with_capacity(hexed.len());
    let mut digits = false;
    for c in hexed.chars() {
        if c.is_ascii_digit() {
            if !digits {
                out.push('#');
            }
            digits = true;
        } else {
            digits = false;
            out.push(c);
        }
    }
    out
}

fn cut(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// The pieces one file gives: extension, words, runs of four letters, folders above, size.
fn pieces(path: &str, size: u64, out: &mut HashSet<u32>) {
    let q = shape(path);
    let (dir, name) = q.rsplit_once('/').unwrap_or(("", &q));
    let (stem, ext) = match name.rsplit_once('.') {
        Some(("", e)) => (e, e),
        Some((s, e)) => (s, e),
        None => (name, "-"),
    };
    let ext = cut(ext, 8);
    // How deep the file sits tells the save's folder from the one that holds it.
    let level = ["l0", "l1", "l2"][path.matches('/').count().min(2)];
    out.insert(Crc::new().add(level).place());
    out.insert(Crc::new().add(level).add(":").add(ext).place());
    out.insert(Crc::new().add("e:").add(ext).place());
    out.insert(Crc::new().add("n:").add(cut(name, 24)).place());
    let mut words = 0;
    let bytes = stem.as_bytes();
    let class = |b: u8| {
        if b.is_ascii_lowercase() {
            1
        } else if b == b'#' {
            2
        } else {
            0
        }
    };
    let mut i = 0;
    while i < bytes.len() && words < 5 {
        let k = class(bytes[i]);
        let start = i;
        while i < bytes.len() && class(bytes[i]) == k {
            i += 1;
        }
        if k != 0 {
            let w = &stem[start..i];
            out.insert(Crc::new().add("w:").add(w).place());
            if words < 2 {
                out.insert(Crc::new().add(level).add(":").add(w).place());
            }
            if words < 3 {
                out.insert(Crc::new().add("x:").add(ext).add(":").add(w).place());
            }
            words += 1;
        }
    }
    let mut s = String::from("^");
    s.extend(stem.chars().take(20).map(|c| {
        if c.is_ascii_lowercase() || c == '#' {
            c
        } else {
            '_'
        }
    }));
    s.push('$');
    for i in 0..s.len().saturating_sub(3) {
        out.insert(Crc::new().add("g:").add(&s[i..i + 4]).place());
    }
    for d in dir.rsplit('/').take(2).filter(|d| !d.is_empty()) {
        out.insert(Crc::new().add("d:").add(d).place());
    }
    let b = if size < 1 { 0 } else { size.ilog2() / 2 }.to_string();
    out.insert(Crc::new().add("s:").add(&b).place());
    out.insert(Crc::new().add("z:").add(ext).add(":").add(&b).place());
}

impl NamesLayer {
    pub(crate) fn read(bytes: &[u8], off: &mut usize) -> Result<Self, String> {
        let count = read_u32(bytes, off)? as usize;
        let scale = read_f32(bytes, off)?;
        let bias = read_f32(bytes, off)?;
        let weights: Vec<i8> = bytes[*off..]
            .get(..count)
            .ok_or("unexpected EOF reading the names layer")?
            .iter()
            .map(|&b| b as i8)
            .collect();
        if weights.is_empty() || !scale.is_finite() || !bias.is_finite() {
            return Err("corrupt names layer in model".into());
        }
        *off += count;
        Ok(Self {
            weights,
            scale,
            bias,
        })
    }

    /// `files`: path below the folder and size. `NaN`, the trees' word for unknown, when
    /// there is nothing to read.
    pub fn mark(&self, files: &[(String, u64)]) -> f32 {
        if files.is_empty() {
            return f32::NAN;
        }
        // In order: a sum taken in another order can end in another last digit, and the
        // trees cut at exact values.
        let mut count: BTreeMap<u32, u32> = BTreeMap::new();
        let mut own = HashSet::new();
        for (p, s) in files {
            own.clear();
            pieces(p, *s, &mut own);
            for h in &own {
                *count.entry(*h).or_default() += 1;
            }
        }
        let n = files.len() as f64;
        let sum: f64 = count
            .iter()
            .map(|(h, k)| {
                let w = self.weights[*h as usize % self.weights.len()] as f64;
                (*k as f64 / n).sqrt() * w
            })
            .sum();
        (sum * self.scale as f64 + self.bias as f64) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer() -> NamesLayer {
        NamesLayer {
            weights: (0..4096i32)
                .map(|i| ((i * 7919) % 255 - 127) as i8)
                .collect(),
            scale: 0.001,
            bias: -0.25,
        }
    }

    /// The expected marks come out of the trainer's `names.py` with these same weights. A
    /// name hashed one place off here is a model reading words it never learned.
    #[test]
    fn the_marks_are_the_ones_the_trainer_computes() {
        type Case = (&'static [(&'static str, u64)], f32);
        let cases: &[Case] = &[
            (&[("save01.sav", 40_960)], 0.295000),
            (
                &[
                    ("Player.log", 21_076),
                    ("Unity/94f078e7-d835-4e7a-951c-37e3ba67a045/config", 293),
                ],
                -0.573148,
            ),
            (
                &[
                    ("slot_1/world.dat", 1_048_576),
                    ("slot_1/backup/world.dat.bak", 1_048_576),
                    ("slot_2/world.dat", 0),
                ],
                0.380823,
            ),
            (&[("steam_autocloud.vdf", 52)], -0.058000),
            (
                &[
                    ("76561198000000001/profile.save", 3000),
                    ("76561198000000001/settings.ini", 800),
                ],
                -0.528462,
            ),
            (&[("Ñandú 3/セーブ.dat", 512), ("README", 10)], 0.118403),
            (
                &[(".hidden", 5), ("a.b.c.VeryLongExtension", 70_000)],
                -0.025691,
            ),
            (
                &[
                    ("deadbeef00/abcdef12.bin", 9),
                    ("Save Game 12 (copy) of the third run.json", 123_456_789),
                ],
                0.382091,
            ),
        ];
        for (files, want) in cases {
            let owned: Vec<(String, u64)> =
                files.iter().map(|(p, s)| (p.to_string(), *s)).collect();
            let got = layer().mark(&owned);
            assert!((got - want).abs() < 1e-5, "{files:?}: {got}, not {want}");
        }
        assert!(layer().mark(&[]).is_nan());
    }

    #[test]
    fn a_layer_that_lies_about_its_size_is_refused() {
        let bytes = |count: u32, scale: f32, held: usize| {
            let mut b = count.to_le_bytes().to_vec();
            b.extend(scale.to_le_bytes());
            b.extend(0f32.to_le_bytes());
            b.resize(12 + held, 1);
            b
        };
        let read = |b: &[u8]| NamesLayer::read(b, &mut 0);
        assert_eq!(read(&bytes(8, 0.1, 8)).unwrap().weights.len(), 8);
        for bad in [
            bytes(9, 0.1, 8),
            bytes(u32::MAX, 0.1, 8),
            bytes(0, 0.1, 0),
            bytes(8, f32::NAN, 8),
            vec![1, 0, 0],
        ] {
            assert!(read(&bad).is_err());
        }
    }
}
