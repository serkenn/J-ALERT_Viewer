//! Login credentials for the management screen.
//!
//! 固定初期パスワードは公知でそのままでは危険なため本実装では
//! 採用しない。代わりに初回起動時に運用者がパスワードを決め、実行ファイルの隣の
//! `jalert-credentials.json` にソルト付き SHA-256 ハッシュで保存する（平文では
//! 保存しない）。ファイルが存在しなければ「初回起動」とみなし、設定画面を出す。

use super::Role;
use std::path::PathBuf;

/// Stored per-role password hashes. Persisted as JSON next to the executable.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Credentials {
    /// Random per-install salt (hex), mixed into every hash.
    salt: String,
    /// hex SHA-256(salt || password) for each user type.
    sysadm: String,
    operator: String,
    user: String,
}

impl Credentials {
    /// Build a credentials set from freshly chosen passwords (ALL order:
    /// システム管理者 / 運用管理者 / 一般利用者), generating a random salt.
    pub fn new(sysadm: &str, operator: &str, user: &str) -> Self {
        let salt = random_salt();
        let salt_hex = to_hex(&salt);
        Credentials {
            sysadm: hash_password(&salt, sysadm),
            operator: hash_password(&salt, operator),
            user: hash_password(&salt, user),
            salt: salt_hex,
        }
    }

    fn field(&self, role: Role) -> &str {
        match role {
            Role::Sysadm => &self.sysadm,
            Role::Operator => &self.operator,
            Role::User => &self.user,
        }
    }

    /// Check a password against the stored hash for `role`.
    pub fn verify(&self, role: Role, password: &str) -> bool {
        let Some(salt) = from_hex(&self.salt) else { return false };
        let got = hash_password(&salt, password);
        // Constant-ish comparison; inputs are short and local so this is ample.
        let want = self.field(role);
        got.len() == want.len() && got.bytes().zip(want.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
    }

    /// Path of the credentials file, next to the executable (fallback: cwd),
    /// matching where the log file is placed.
    fn path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("jalert-credentials.json")))
            .unwrap_or_else(|| PathBuf::from("jalert-credentials.json"))
    }

    /// Load stored credentials, or `None` if none exist yet (first run) or the
    /// file is unreadable/corrupt.
    pub fn load() -> Option<Self> {
        let data = std::fs::read_to_string(Self::path()).ok()?;
        serde_json::from_str(&data).ok()
    }

    /// Persist to disk.
    pub fn save(&self) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(Self::path(), json)
    }
}

fn hash_password(salt: &[u8], password: &str) -> String {
    let mut buf = Vec::with_capacity(salt.len() + password.len());
    buf.extend_from_slice(salt);
    buf.extend_from_slice(password.as_bytes());
    to_hex(&sha256(&buf))
}

/// 16 bytes of best-effort randomness for the salt, mixed from the clock, the
/// PID, a heap address, and an OS-seeded hasher, then run through SHA-256. This
/// only needs to defeat precomputed/rainbow tables, not be cryptographically
/// unpredictable, so this is sufficient without pulling in an RNG crate.
fn random_salt() -> [u8; 16] {
    use std::hash::{BuildHasher, Hasher};
    use std::time::{SystemTime, UNIX_EPOCH};

    let mut seed = Vec::new();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&std::process::id().to_le_bytes());
    let heap = Box::new(0u8);
    let addr = &*heap as *const u8 as usize;
    seed.extend_from_slice(&addr.to_le_bytes());
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write(&seed);
    seed.extend_from_slice(&h.finish().to_le_bytes());

    let d = sha256(&seed);
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&d[..16]);
    salt
}

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(char::from_digit((b >> 4) as u32, 16).unwrap());
        s.push(char::from_digit((b & 0xf) as u32, 16).unwrap());
    }
    s
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let b = s.as_bytes();
    (0..b.len() / 2)
        .map(|i| {
            let hi = (b[2 * i] as char).to_digit(16)?;
            let lo = (b[2 * i + 1] as char).to_digit(16)?;
            Some((hi * 16 + lo) as u8)
        })
        .collect()
}

// ---- SHA-256 (FIPS 180-4), self-contained to avoid a crypto dependency ----

#[rustfmt::skip]
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256(msg: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];

    // Pad: 0x80, then zeros, then 64-bit big-endian bit length.
    let mut data = msg.to_vec();
    let bit_len = (msg.len() as u64).wrapping_mul(8);
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());

    for block in data.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }

        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ ((!v[4]) & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            to_hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            to_hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            to_hex(&sha256(b"The quick brown fox jumps over the lazy dog")),
            "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
        );
    }

    #[test]
    fn verify_roundtrip() {
        let c = Credentials::new("adminpass", "operpass", "userpass");
        assert!(c.verify(Role::Sysadm, "adminpass"));
        assert!(c.verify(Role::Operator, "operpass"));
        assert!(c.verify(Role::User, "userpass"));
        assert!(!c.verify(Role::Sysadm, "operpass"));
        assert!(!c.verify(Role::User, "wrong"));
    }

    #[test]
    fn hex_roundtrip() {
        let bytes = vec![0x00, 0x0f, 0xa5, 0xff, 0x10];
        assert_eq!(from_hex(&to_hex(&bytes)), Some(bytes));
        assert_eq!(from_hex("xyz"), None);
    }
}
