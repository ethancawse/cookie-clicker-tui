//! Bit-exact port of David Bau's ARC4 `Math.seedrandom` (`main.js:702`).
//!
//! Cookie Clicker uses `Math.seedrandom(seed)` for Grimoire spell outcomes & backfires,
//! Sugar Lump type selection, Garden mutations, Stock Market randomness, and `choose()`.
//! Matching IEEE-754 output bit-for-bit guarantees deterministic parity with JS.

const WIDTH: usize = 256;
const CHUNKS: usize = 6;
const START_DENOM: f64 = 281_474_976_710_656.0; // 256^6 = 2^48
const SIGNIFICANCE: f64 = 4_503_599_627_370_496.0; // 2^52
const OVERFLOW: f64 = 9_007_199_254_740_992.0; // 2^53

#[derive(Clone, Debug)]
pub struct SeedRng {
    i: usize,
    j: usize,
    s: [u8; WIDTH],
}

impl SeedRng {
    /// Create a seeded PRNG from a UTF-16 code-unit string (exact JS `Math.seedrandom(str)`).
    pub fn from_seed(seed: &str) -> Self {
        let mut key: Vec<u8> = Vec::new();
        mix_key(seed, &mut key);
        Self::from_key(&key)
    }

    /// Create an entropy-seeded PRNG (equivalent to unseeded `Math.seedrandom()`).
    pub fn from_entropy() -> Self {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pid = std::process::id();
        let addr = &now as *const u128 as usize;
        let seed = format!("{now}-{pid}-{addr}");
        Self::from_seed(&seed)
    }

    fn from_key(key_in: &[u8]) -> Self {
        let key: &[u8] = if key_in.is_empty() { &[0u8] } else { key_in };
        let key_len = key.len();
        let mut s = [0u8; WIDTH];
        for (idx, slot) in s.iter_mut().enumerate() {
            *slot = idx as u8;
        }
        let mut j: usize = 0;
        for i in 0..WIDTH {
            let t = s[i];
            j = (j + key[i % key_len] as usize + t as usize) & 0xff;
            s[i] = s[j];
            s[j] = t;
        }
        let mut rng = Self { i: 0, j: 0, s };
        // Discard initial 256 bytes (ARC4-drop256, exact David Bau seedrandom behavior).
        rng.gen_bytes(WIDTH);
        rng
    }

    #[inline]
    fn gen_bytes(&mut self, mut count: usize) -> f64 {
        let mut out = 0.0_f64;
        let mut i = self.i;
        let mut j = self.j;
        while count > 0 {
            count -= 1;
            i = (i + 1) & 0xff;
            let t = self.s[i];
            j = (j + t as usize) & 0xff;
            let u = self.s[j];
            self.s[i] = u;
            self.s[j] = t;
            let idx = (u as usize + t as usize) & 0xff;
            out = out * 256.0 + self.s[idx] as f64;
        }
        self.i = i;
        self.j = j;
        out
    }

    /// Generate an IEEE-754 double in `[0.0, 1.0)`, bit-identical to `Math.random()` after `Math.seedrandom(seed)`.
    pub fn next_f64(&mut self) -> f64 {
        let mut n = self.gen_bytes(CHUNKS);
        let mut d = START_DENOM;
        let mut x: u32 = 0;
        while n < SIGNIFICANCE {
            n = (n + x as f64) * 256.0;
            d *= 256.0;
            x = self.gen_bytes(1) as u32;
        }
        while n >= OVERFLOW {
            n /= 2.0;
            d /= 2.0;
            x >>= 1;
        }
        (n + x as f64) / d
    }

    /// Equivalent to Cookie Clicker's `choose(arr)`.
    pub fn choose<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() {
            return None;
        }
        let idx = (self.next_f64() * items.len() as f64).floor() as usize;
        items.get(idx.min(items.len() - 1))
    }

    /// Equivalent to `Math.floor(Math.random() * n)`.
    pub fn next_usize(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        ((self.next_f64() * n as f64).floor() as usize).min(n - 1)
    }
}

/// Exact port of `mixkey` (`m(a,b)` in `main.js:702`), iterating JS UTF-16 code units.
fn mix_key(seed: &str, key: &mut Vec<u8>) {
    let mut smear: i32 = 0;
    for (idx, code_unit) in seed.encode_utf16().enumerate() {
        let pos = idx & 0xff;
        let prev = if pos < key.len() {
            19 * (key[pos] as i32)
        } else {
            0
        };
        smear ^= prev;
        let mixed = ((smear.wrapping_add(code_unit as i32)) & 0xff) as u8;
        if pos < key.len() {
            key[pos] = mixed;
        } else {
            key.push(mixed);
        }
    }
}

/// Convenience helper mirroring `Math.seedrandom(seed); var r = Math.random();`.
pub fn seeded_random_one(seed: &str) -> f64 {
    SeedRng::from_seed(seed).next_f64()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bit_exact_match_against_js_main_line_702() {
        let cases: &[(&str, [f64; 3])] = &[
            ("", [0.23144008215179881, 0.27404636548159655, 0.7901279251811976]),
            ("abcde/0", [0.09656340100126484, 0.39837884390274353, 0.5530024705656148]),
            ("kxzpw/17", [0.9508279127874546, 0.9605531750541674, 0.31658386027358904]),
        ];
        for (seed, expected) in cases {
            let mut rng = SeedRng::from_seed(seed);
            for &exp in expected {
                let got = rng.next_f64();
                assert_eq!(got.to_bits(), exp.to_bits(), "seed={seed:?} got={got} exp={exp}");
            }
        }
        let long_seed = "cookie-clicker-".repeat(25);
        let mut rl = SeedRng::from_seed(&long_seed);
        for &exp in &[0.6421246007586847_f64, 0.4036449079905654, 0.8543378092603703] {
            let got = rl.next_f64();
            assert_eq!(got.to_bits(), exp.to_bits(), "long seed mismatch got={got} exp={exp}");
        }
    }
}
