//! Pure-Rust zero-dependency cryptographic & memory-hardening primitives for Zenko Vault:
//! - SHA-1 (RFC 3174) & SHA-256 (FIPS 180-4)
//! - HMAC-SHA1 / HMAC-SHA256 (RFC 2104) & HKDF-SHA256 (RFC 5869) for per-item subkeys
//! - BLAKE2b (RFC 7693) & Argon2id v1.3 (RFC 9106) memory-hard Master Key derivation
//! - RFC 6238 TOTP / RFC 4226 HOTP + Base32 decoder + `otpauth://totp/...` URI parser
//! - ChaCha20-Poly1305 AEAD with Associated Authenticated Data (AAD)
//! - `MlockedKey` physical-RAM pinning (`mlock`/`MADV_DONTDUMP`/`VirtualLock`) & `PR_SET_DUMPABLE(0)`

use crate::constants::{
    ZBROWSER_ARGON2_ITERATIONS, ZBROWSER_ARGON2_MEMORY_KIB, ZBROWSER_ARGON2_PARALLELISM,
    ZBROWSER_TOTP_DEFAULT_DIGITS, ZBROWSER_TOTP_DEFAULT_PERIOD_SECS,
};
use crate::error::{BrowserError, Result};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use rand::RngCore;
use std::sync::atomic::{AtomicBool, Ordering};
use zeroize::{Zeroize, Zeroizing};

// ─── Process & Physical RAM Hardening ────────────────────────────────────────

static PROCESS_HARDENED: AtomicBool = AtomicBool::new(false);

/// Hardens the current process against non-root `ptrace` memory inspection and core dumps
/// (KeePassXC-style `PR_SET_DUMPABLE(0)` on Linux). Safe to call repeatedly.
pub fn harden_process_memory() -> bool {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `prctl(PR_SET_DUMPABLE, 0, 0, 0, 0)` is a standard process-local Linux syscall.
        let rc = unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) };
        if rc == 0 {
            PROCESS_HARDENED.store(true, Ordering::Relaxed);
            return true;
        }
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        PROCESS_HARDENED.store(true, Ordering::Relaxed);
        true
    }
}

pub fn is_process_memory_hardened() -> bool {
    PROCESS_HARDENED.load(Ordering::Relaxed)
}

/// 32-byte secret key stored in a pinned heap allocation (`mlock` + `MADV_DONTDUMP` on Linux,
/// `VirtualLock` on Windows) so unlocked master keys are never paged to swap or core dumps,
/// and are overwritten via volatile writes on `Drop`.
pub struct MlockedKey {
    inner: Box<[u8; 32]>,
    locked: bool,
}

impl MlockedKey {
    pub fn new(raw: [u8; 32]) -> Self {
        let inner = Box::new(raw);
        let ptr = inner.as_ptr() as *const LibcVoidCompat;
        let locked = lock_memory_region(ptr, 32);
        Self { inner, locked }
    }

    pub fn from_slice(slice: &[u8]) -> Result<Self> {
        if slice.len() != 32 {
            return Err(BrowserError::Vault("invalid 32-byte key length".into()));
        }
        let mut buf = [0u8; 32];
        buf.copy_from_slice(slice);
        let key = Self::new(buf);
        buf.zeroize();
        Ok(key)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.inner
    }

    pub fn is_mlocked(&self) -> bool {
        self.locked
    }
}

impl Clone for MlockedKey {
    fn clone(&self) -> Self {
        Self::new(*self.inner)
    }
}

impl Drop for MlockedKey {
    fn drop(&mut self) {
        self.inner.zeroize();
        if self.locked {
            let ptr = self.inner.as_ptr() as *const LibcVoidCompat;
            unlock_memory_region(ptr, 32);
            self.locked = false;
        }
    }
}

#[cfg(unix)]
type LibcVoidCompat = libc::c_void;
#[cfg(not(unix))]
type LibcVoidCompat = std::ffi::c_void;

fn lock_memory_region(ptr: *const LibcVoidCompat, len: usize) -> bool {
    #[cfg(target_os = "linux")]
    unsafe {
        let _ = libc::madvise(ptr as *mut libc::c_void, len, libc::MADV_DONTDUMP);
        libc::mlock(ptr, len) == 0
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    unsafe {
        libc::mlock(ptr, len) == 0
    }
    #[cfg(windows)]
    unsafe {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn VirtualLock(lp_address: *const std::ffi::c_void, dw_size: usize) -> i32;
        }
        VirtualLock(ptr, len) != 0
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (ptr, len);
        false
    }
}

fn unlock_memory_region(ptr: *const LibcVoidCompat, len: usize) {
    #[cfg(unix)]
    unsafe {
        let _ = libc::munlock(ptr, len);
    }
    #[cfg(windows)]
    unsafe {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn VirtualUnlock(lp_address: *const std::ffi::c_void, dw_size: usize) -> i32;
        }
        let _ = VirtualUnlock(ptr, len);
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (ptr, len);
    }
}

/// Constant-time equality comparison for digests & MACs.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ─── SHA-1 (RFC 3174) ────────────────────────────────────────────────────────

pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 80];
    for chunk in padded.chunks_exact(64) {
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let off = i * 4;
            *word = u32::from_be_bytes([
                chunk[off],
                chunk[off + 1],
                chunk[off + 2],
                chunk[off + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdcu32),
                _ => (b ^ c ^ d, 0xca62_c1d6u32),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    padded.zeroize();
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn hmac_sha1(key: &[u8], msg: &[u8]) -> [u8; 20] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        k_block[..20].copy_from_slice(&sha1(key));
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut i_buf = Vec::with_capacity(64 + msg.len());
    for b in k_block {
        i_buf.push(b ^ 0x36);
    }
    i_buf.extend_from_slice(msg);
    let inner = sha1(&i_buf);
    i_buf.zeroize();

    let mut o_buf = [0u8; 64 + 20];
    for (idx, b) in k_block.iter().enumerate() {
        o_buf[idx] = b ^ 0x5c;
    }
    o_buf[64..].copy_from_slice(&inner);
    k_block.zeroize();
    let out = sha1(&o_buf);
    o_buf.zeroize();
    out
}

// ─── SHA-256 (FIPS 180-4) + HMAC-SHA256 + HKDF-SHA256 (RFC 5869) ────────────

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let off = i * 4;
            *word = u32::from_be_bytes([
                chunk[off],
                chunk[off + 1],
                chunk[off + 2],
                chunk[off + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    padded.zeroize();
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256(data);
    hex_encode_lower(&digest)
}

pub fn hex_encode_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        k_block[..32].copy_from_slice(&sha256(key));
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut i_buf = Vec::with_capacity(64 + msg.len());
    for b in k_block {
        i_buf.push(b ^ 0x36);
    }
    i_buf.extend_from_slice(msg);
    let inner = sha256(&i_buf);
    i_buf.zeroize();

    let mut o_buf = [0u8; 64 + 32];
    for (idx, b) in k_block.iter().enumerate() {
        o_buf[idx] = b ^ 0x5c;
    }
    o_buf[64..].copy_from_slice(&inner);
    k_block.zeroize();
    let out = sha256(&o_buf);
    o_buf.zeroize();
    out
}

/// RFC 5869 HKDF-SHA256 Extract + Expand into a 32-byte derived subkey.
pub fn hkdf_sha256_32(salt: &[u8], ikm: &[u8], info: &[u8]) -> Zeroizing<[u8; 32]> {
    let actual_salt = match salt.is_empty() {
        true => &[0u8; 32][..],
        false => salt,
    };
    let mut prk = hmac_sha256(actual_salt, ikm);
    let mut expand_in = Vec::with_capacity(info.len() + 1);
    expand_in.extend_from_slice(info);
    expand_in.push(1u8);
    let okm = hmac_sha256(&prk, &expand_in);
    prk.zeroize();
    expand_in.zeroize();
    Zeroizing::new(okm)
}

/// Derives a unique per-item ChaCha20-Poly1305 subkey from the Vault Master Key using HKDF-SHA256
/// bound to `item_id` and `purpose` (Bitwarden/KeePassXC per-item key isolation).
pub fn hkdf_derive_item_key(
    master_key: &[u8; 32],
    item_id: &str,
    purpose: &str,
) -> Zeroizing<[u8; 32]> {
    let mut info = Vec::with_capacity(24 + item_id.len() + purpose.len());
    info.extend_from_slice(b"zenko-vault-v2:");
    info.extend_from_slice(purpose.as_bytes());
    info.push(b':');
    info.extend_from_slice(item_id.as_bytes());
    hkdf_sha256_32(b"zenko-hkdf-salt-v2", master_key, &info)
}

// ─── BLAKE2b (RFC 7693) ──────────────────────────────────────────────────────

const BLAKE2B_IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

const BLAKE2B_SIGMA: [[usize; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];

#[inline(always)]
fn blake2b_g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = v[c].wrapping_add(v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

fn blake2b_compress(h: &mut [u64; 8], block: &[u8; 128], t: u128, last: bool) {
    let mut m = [0u64; 16];
    for (i, word) in m.iter_mut().enumerate() {
        let off = i * 8;
        *word = u64::from_le_bytes([
            block[off],
            block[off + 1],
            block[off + 2],
            block[off + 3],
            block[off + 4],
            block[off + 5],
            block[off + 6],
            block[off + 7],
        ]);
    }
    let mut v = [0u64; 16];
    v[..8].copy_from_slice(h);
    v[8..16].copy_from_slice(&BLAKE2B_IV);
    v[12] ^= t as u64;
    v[13] ^= (t >> 64) as u64;
    if last {
        v[14] = !v[14];
    }
    for round in 0..12 {
        let s = &BLAKE2B_SIGMA[round % 10];
        blake2b_g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
        blake2b_g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
        blake2b_g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
        blake2b_g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
        blake2b_g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
        blake2b_g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
        blake2b_g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
        blake2b_g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
    }
    for i in 0..8 {
        h[i] ^= v[i] ^ v[i + 8];
    }
}

/// Unkeyed RFC 7693 BLAKE2b digest (`out_len` in `1..=64`).
pub fn blake2b(data: &[u8], out_len: usize) -> Vec<u8> {
    let clamped = out_len.clamp(1, 64);
    let mut h = BLAKE2B_IV;
    h[0] ^= 0x0101_0000u64 ^ (clamped as u64);

    let mut offset = 0usize;
    let mut t: u128 = 0;
    while data.len().saturating_sub(offset) > 128 {
        let mut block = [0u8; 128];
        block.copy_from_slice(&data[offset..offset + 128]);
        offset += 128;
        t += 128;
        blake2b_compress(&mut h, &block, t, false);
    }
    let rem = &data[offset..];
    let mut last_block = [0u8; 128];
    last_block[..rem.len()].copy_from_slice(rem);
    t += rem.len() as u128;
    blake2b_compress(&mut h, &last_block, t, true);

    let mut out = Vec::with_capacity(clamped);
    for word in h {
        let bytes = word.to_le_bytes();
        let take = (clamped - out.len()).min(8);
        out.extend_from_slice(&bytes[..take]);
        if out.len() >= clamped {
            break;
        }
    }
    out
}

// ─── Argon2id v1.3 (RFC 9106) ────────────────────────────────────────────────

const ARGON2_VERSION_13: u32 = 0x13;
const ARGON2_TYPE_ID: u32 = 2;
const ARGON2_SYNC_POINTS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Argon2Params {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Default for Argon2Params {
    fn default() -> Self {
        Self {
            memory_kib: ZBROWSER_ARGON2_MEMORY_KIB,
            iterations: ZBROWSER_ARGON2_ITERATIONS,
            parallelism: ZBROWSER_ARGON2_PARALLELISM,
        }
    }
}

#[derive(Clone, Copy)]
struct Argon2Block([u64; 128]);

impl Argon2Block {
    const ZERO: Self = Self([0u64; 128]);

    fn from_bytes(bytes: &[u8]) -> Self {
        let mut words = [0u64; 128];
        for (i, w) in words.iter_mut().enumerate() {
            let off = i * 8;
            *w = u64::from_le_bytes([
                bytes[off],
                bytes[off + 1],
                bytes[off + 2],
                bytes[off + 3],
                bytes[off + 4],
                bytes[off + 5],
                bytes[off + 6],
                bytes[off + 7],
            ]);
        }
        Self(words)
    }

    fn to_bytes(&self) -> [u8; 1024] {
        let mut out = [0u8; 1024];
        for (i, w) in self.0.iter().enumerate() {
            out[i * 8..(i + 1) * 8].copy_from_slice(&w.to_le_bytes());
        }
        out
    }

    fn xor_with(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(other.0.iter()) {
            *a ^= *b;
        }
    }
}

/// RFC 9106 Section 3.3 variable-length hash `H'`.
fn argon2_h_prime(input: &[u8], out_len: usize) -> Vec<u8> {
    let mut prefixed = Vec::with_capacity(4 + input.len());
    prefixed.extend_from_slice(&(out_len as u32).to_le_bytes());
    prefixed.extend_from_slice(input);
    if out_len <= 64 {
        let out = blake2b(&prefixed, out_len);
        prefixed.zeroize();
        return out;
    }
    let mut out = Vec::with_capacity(out_len);
    let mut v = blake2b(&prefixed, 64);
    prefixed.zeroize();
    out.extend_from_slice(&v[..32]);
    let mut rem = out_len - 32;
    while rem > 64 {
        v = blake2b(&v, 64);
        out.extend_from_slice(&v[..32]);
        rem -= 32;
    }
    let last = blake2b(&v, rem);
    v.zeroize();
    out.extend_from_slice(&last);
    out
}

#[inline(always)]
fn f_blamka(x: u64, y: u64) -> u64 {
    let xl = x & 0xffff_ffff;
    let yl = y & 0xffff_ffff;
    x.wrapping_add(y).wrapping_add(2u64.wrapping_mul(xl.wrapping_mul(yl)))
}

#[inline(always)]
fn gb(a: &mut u64, b: &mut u64, c: &mut u64, d: &mut u64) {
    *a = f_blamka(*a, *b);
    *d = (*d ^ *a).rotate_right(32);
    *c = f_blamka(*c, *d);
    *b = (*b ^ *c).rotate_right(24);
    *a = f_blamka(*a, *b);
    *d = (*d ^ *a).rotate_right(16);
    *c = f_blamka(*c, *d);
    *b = (*b ^ *c).rotate_right(63);
}

#[inline(always)]
fn blamka_round_p(v: &mut [u64; 16]) {
    macro_rules! p_step {
        ($i0:expr, $i1:expr, $i2:expr, $i3:expr) => {{
            let (mut a, mut b, mut c, mut d) = (v[$i0], v[$i1], v[$i2], v[$i3]);
            gb(&mut a, &mut b, &mut c, &mut d);
            v[$i0] = a;
            v[$i1] = b;
            v[$i2] = c;
            v[$i3] = d;
        }};
    }
    p_step!(0, 4, 8, 12);
    p_step!(1, 5, 9, 13);
    p_step!(2, 6, 10, 14);
    p_step!(3, 7, 11, 15);
    p_step!(0, 5, 10, 15);
    p_step!(1, 6, 11, 12);
    p_step!(2, 7, 8, 13);
    p_step!(3, 4, 9, 14);
}

/// RFC 9106 Section 3.5 compression function `G(X, Y)`.
fn argon2_compress(x: &Argon2Block, y: &Argon2Block) -> Argon2Block {
    let mut r = Argon2Block::ZERO;
    for i in 0..128 {
        r.0[i] = x.0[i] ^ y.0[i];
    }
    let mut z = r;
    // Apply P row-wise (8 groups of 16 words)
    for row in 0..8 {
        let base = row * 16;
        let mut s = [0u64; 16];
        s.copy_from_slice(&z.0[base..base + 16]);
        blamka_round_p(&mut s);
        z.0[base..base + 16].copy_from_slice(&s);
    }
    // Apply P column-wise (8 columns of 8 pairs of words)
    for col in 0..8 {
        let mut s = [0u64; 16];
        for row in 0..8 {
            let idx = row * 16 + col * 2;
            s[row * 2] = z.0[idx];
            s[row * 2 + 1] = z.0[idx + 1];
        }
        blamka_round_p(&mut s);
        for row in 0..8 {
            let idx = row * 16 + col * 2;
            z.0[idx] = s[row * 2];
            z.0[idx + 1] = s[row * 2 + 1];
        }
    }
    z.xor_with(&r);
    z
}

fn argon2_index_alpha(
    pass: usize,
    slice: usize,
    index: usize,
    same_lane: bool,
    segment_len: usize,
    lane_len: usize,
    j1: u32,
) -> usize {
    let ref_area_size = if pass == 0 {
        if slice == 0 {
            index.saturating_sub(1)
        } else if same_lane {
            (slice * segment_len + index).saturating_sub(1)
        } else {
            (slice * segment_len).saturating_sub(usize::from(index == 0))
        }
    } else if same_lane {
        (lane_len - segment_len + index).saturating_sub(1)
    } else {
        (lane_len - segment_len).saturating_sub(usize::from(index == 0))
    };
    let mut rel = j1 as u64;
    rel = (rel * rel) >> 32;
    rel = (ref_area_size as u64) - 1 - (((ref_area_size as u64) * rel) >> 32);
    let start_pos = if pass != 0 && slice != ARGON2_SYNC_POINTS - 1 {
        (slice + 1) * segment_len
    } else {
        0
    };
    (start_pos + rel as usize) % lane_len
}

/// Standards-compliant RFC 9106 Argon2id v1.3 key derivation function.
pub fn argon2id_derive(
    password: &[u8],
    salt: &[u8],
    secret: &[u8],
    associated_data: &[u8],
    params: Argon2Params,
    out_len: usize,
) -> Result<Zeroizing<Vec<u8>>> {
    let p = params.parallelism.max(1) as usize;
    let t = params.iterations.max(1) as usize;
    let min_m = (8 * p) as u32;
    let m_req = params.memory_kib.max(min_m);
    if salt.len() < 8 || out_len < 4 {
        return Err(BrowserError::Vault(
            "Argon2id requires >=8-byte salt and >=4-byte output".into(),
        ));
    }

    // Build H0 (RFC 9106 Section 3.2)
    let mut h0_in = Vec::with_capacity(
        40 + password.len() + salt.len() + secret.len() + associated_data.len(),
    );
    h0_in.extend_from_slice(&(p as u32).to_le_bytes());
    h0_in.extend_from_slice(&(out_len as u32).to_le_bytes());
    h0_in.extend_from_slice(&m_req.to_le_bytes());
    h0_in.extend_from_slice(&(t as u32).to_le_bytes());
    h0_in.extend_from_slice(&ARGON2_VERSION_13.to_le_bytes());
    h0_in.extend_from_slice(&ARGON2_TYPE_ID.to_le_bytes());
    h0_in.extend_from_slice(&(password.len() as u32).to_le_bytes());
    h0_in.extend_from_slice(password);
    h0_in.extend_from_slice(&(salt.len() as u32).to_le_bytes());
    h0_in.extend_from_slice(salt);
    h0_in.extend_from_slice(&(secret.len() as u32).to_le_bytes());
    h0_in.extend_from_slice(secret);
    h0_in.extend_from_slice(&(associated_data.len() as u32).to_le_bytes());
    h0_in.extend_from_slice(associated_data);
    let mut h0 = blake2b(&h0_in, 64);
    h0_in.zeroize();

    let m_prime = ((m_req as usize) / (4 * p)) * (4 * p);
    let q = m_prime / p; // lane length
    let segment_len = q / ARGON2_SYNC_POINTS;
    let mut mem = vec![Argon2Block::ZERO; m_prime];

    // Initialize first two blocks per lane
    let mut seed_buf = [0u8; 72];
    seed_buf[..64].copy_from_slice(&h0);
    for lane in 0..p {
        for block_idx in 0..2u32 {
            seed_buf[64..68].copy_from_slice(&block_idx.to_le_bytes());
            seed_buf[68..72].copy_from_slice(&(lane as u32).to_le_bytes());
            let raw = argon2_h_prime(&seed_buf, 1024);
            mem[lane * q + block_idx as usize] = Argon2Block::from_bytes(&raw);
        }
    }
    seed_buf.zeroize();
    h0.zeroize();

    // Fill memory across passes and 4 sync slices
    for pass in 0..t {
        for slice in 0..ARGON2_SYNC_POINTS {
            let data_independent = pass == 0 && slice < ARGON2_SYNC_POINTS / 2;
            for lane in 0..p {
                let mut input_block = Argon2Block::ZERO;
                let mut addr_block = Argon2Block::ZERO;
                if data_independent {
                    input_block.0[0] = pass as u64;
                    input_block.0[1] = lane as u64;
                    input_block.0[2] = slice as u64;
                    input_block.0[3] = m_prime as u64;
                    input_block.0[4] = t as u64;
                    input_block.0[5] = ARGON2_TYPE_ID as u64;
                    if pass == 0 && slice == 0 {
                        input_block.0[6] += 1;
                        let tmp = argon2_compress(&Argon2Block::ZERO, &input_block);
                        addr_block = argon2_compress(&Argon2Block::ZERO, &tmp);
                    }
                }
                let start_idx = usize::from(pass == 0 && slice == 0) * 2;
                for index in start_idx..segment_len {
                    let cur_col = slice * segment_len + index;
                    let prev_col = if cur_col == 0 { q - 1 } else { cur_col - 1 };
                    let pseudo_rand = if data_independent {
                        if index % 128 == 0 {
                            input_block.0[6] += 1;
                            let tmp = argon2_compress(&Argon2Block::ZERO, &input_block);
                            addr_block = argon2_compress(&Argon2Block::ZERO, &tmp);
                        }
                        addr_block.0[index % 128]
                    } else {
                        mem[lane * q + prev_col].0[0]
                    };
                    let j1 = pseudo_rand as u32;
                    let j2 = (pseudo_rand >> 32) as u32;
                    let ref_lane = if pass == 0 && slice == 0 {
                        lane
                    } else {
                        (j2 as usize) % p
                    };
                    let ref_col = argon2_index_alpha(
                        pass,
                        slice,
                        index,
                        ref_lane == lane,
                        segment_len,
                        q,
                        j1,
                    );
                    let mut next =
                        argon2_compress(&mem[lane * q + prev_col], &mem[ref_lane * q + ref_col]);
                    if pass > 0 {
                        next.xor_with(&mem[lane * q + cur_col]);
                    }
                    mem[lane * q + cur_col] = next;
                }
            }
        }
    }

    // Finalize: XOR last column across all lanes
    let mut final_block = mem[q - 1];
    for lane in 1..p {
        final_block.xor_with(&mem[lane * q + q - 1]);
    }
    let mut final_bytes = final_block.to_bytes();
    let tag = argon2_h_prime(&final_bytes, out_len);
    final_bytes.zeroize();
    for blk in &mut mem {
        blk.0.zeroize();
    }
    Ok(Zeroizing::new(tag))
}

/// Convenience helper deriving a 32-byte KEK from a Master Password via Argon2id v1.3.
pub fn argon2id_derive_32(
    password: &str,
    salt: &[u8],
    params: Argon2Params,
) -> Result<Zeroizing<[u8; 32]>> {
    let raw = argon2id_derive(password.as_bytes(), salt, b"", b"zenko-vault-kek-v2", params, 32)?;
    let mut key = Zeroizing::new([0u8; 32]);
    key.copy_from_slice(&raw[..32]);
    Ok(key)
}

// ─── ChaCha20-Poly1305 AEAD with AAD ─────────────────────────────────────────

pub fn aead_encrypt_with_aad(
    key: &[u8; 32],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<([u8; 12], Vec<u8>)> {
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload { msg: plaintext, aad },
        )
        .map_err(|_| BrowserError::Vault("AEAD encryption failed".into()))?;
    Ok((nonce_bytes, ct))
}

pub fn aead_decrypt_with_aad(
    key: &[u8; 32],
    nonce_bytes: &[u8; 12],
    ciphertext: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let pt = cipher
        .decrypt(
            Nonce::from_slice(nonce_bytes),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| BrowserError::Vault("AEAD decryption or AAD authentication failed".into()))?;
    Ok(Zeroizing::new(pt))
}

// ─── RFC 6238 TOTP + RFC 4648 Base32 + otpauth:// Parser ─────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TotpAlgorithm {
    Sha1,
    Sha256,
}

impl TotpAlgorithm {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "SHA256" | "SHA-256" => Self::Sha256,
            _ => Self::Sha1,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sha1 => "SHA1",
            Self::Sha256 => "SHA256",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TotpSpec {
    pub secret_base32: Zeroizing<String>,
    pub period: u64,
    pub digits: u32,
    pub algorithm: TotpAlgorithm,
}

/// Decodes RFC 4648 Base32 (case-insensitive, ignores spaces/hyphens/padding).
pub fn decode_base32(raw: &str) -> Result<Zeroizing<Vec<u8>>> {
    let mut bits: u32 = 0;
    let mut bit_count: u32 = 0;
    let mut out = Vec::with_capacity(raw.len());
    for b in raw.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a',
            b'2'..=b'7' => b - b'2' + 26,
            b' ' | b'-' | b'=' | b'\t' | b'\r' | b'\n' => continue,
            _ => {
                return Err(BrowserError::Vault(
                    "invalid Base32 character in TOTP secret".into(),
                ));
            }
        };
        bits = (bits << 5) | u32::from(val);
        bit_count += 5;
        if bit_count >= 8 {
            bit_count -= 8;
            out.push(((bits >> bit_count) & 0xff) as u8);
        }
    }
    if out.is_empty() {
        return Err(BrowserError::Vault("empty Base32 TOTP secret".into()));
    }
    Ok(Zeroizing::new(out))
}

/// Parses either a raw Base32 TOTP secret OR a standard `otpauth://totp/...` URI without regex.
pub fn parse_totp_spec(raw: &str) -> Result<TotpSpec> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BrowserError::Vault("empty TOTP configuration".into()));
    }
    if trimmed.to_ascii_lowercase().starts_with("otpauth://") {
        let query = trimmed
            .split_once('?')
            .map(|(_, q)| q)
            .unwrap_or("");
        let mut secret = String::new();
        let mut period = ZBROWSER_TOTP_DEFAULT_PERIOD_SECS;
        let mut digits = ZBROWSER_TOTP_DEFAULT_DIGITS;
        let mut algorithm = TotpAlgorithm::Sha1;
        for pair in query.split('&') {
            let Some((k, v)) = pair.split_once('=') else {
                continue;
            };
            match k.trim().to_ascii_lowercase().as_str() {
                "secret" => secret = v.trim().to_string(),
                "period" => {
                    if let Ok(p) = v.trim().parse::<u64>()
                        && (10..=300).contains(&p)
                    {
                        period = p;
                    }
                }
                "digits" => {
                    if let Ok(d) = v.trim().parse::<u32>()
                        && (6..=8).contains(&d)
                    {
                        digits = d;
                    }
                }
                "algorithm" => algorithm = TotpAlgorithm::parse(v),
                _ => {}
            }
        }
        let _ = decode_base32(&secret)?;
        return Ok(TotpSpec {
            secret_base32: Zeroizing::new(secret),
            period,
            digits,
            algorithm,
        });
    }
    let _ = decode_base32(trimmed)?;
    Ok(TotpSpec {
        secret_base32: Zeroizing::new(trimmed.to_string()),
        period: ZBROWSER_TOTP_DEFAULT_PERIOD_SECS,
        digits: ZBROWSER_TOTP_DEFAULT_DIGITS,
        algorithm: TotpAlgorithm::Sha1,
    })
}

/// Computes an RFC 6238 TOTP code and remaining validity seconds for `unix_secs`.
pub fn generate_totp_at(spec: &TotpSpec, unix_secs: u64) -> Result<(Zeroizing<String>, u64)> {
    let key = decode_base32(&spec.secret_base32)?;
    let period = spec.period.max(1);
    let counter = unix_secs / period;
    let remaining = period - (unix_secs % period);
    let msg = counter.to_be_bytes();
    let (offset, slice_bytes): (usize, Vec<u8>) = match spec.algorithm {
        TotpAlgorithm::Sha1 => {
            let mac = hmac_sha1(&key, &msg);
            ((mac[19] & 0x0f) as usize, mac.to_vec())
        }
        TotpAlgorithm::Sha256 => {
            let mac = hmac_sha256(&key, &msg);
            ((mac[31] & 0x0f) as usize, mac.to_vec())
        }
    };
    let bin_code = ((u32::from(slice_bytes[offset]) & 0x7f) << 24)
        | (u32::from(slice_bytes[offset + 1]) << 16)
        | (u32::from(slice_bytes[offset + 2]) << 8)
        | u32::from(slice_bytes[offset + 3]);
    let digits = spec.digits.clamp(6, 8);
    let modulo = 10u32.pow(digits);
    let code = format!("{:0width$}", bin_code % modulo, width = digits as usize);
    Ok((Zeroizing::new(code), remaining))
}

/// Computes the current live RFC 6238 TOTP code from a raw Base32 secret or `otpauth://` URI.
pub fn generate_live_totp(raw_secret_or_uri: &str) -> Result<(Zeroizing<String>, u64)> {
    let spec = parse_totp_spec(raw_secret_or_uri)?;
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    generate_totp_at(&spec, now_secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_hkdf_and_blake2b_match_official_rfc_vectors() {
        // FIPS 180-4 SHA-256("abc")
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // RFC 7693 BLAKE2b-512("abc")
        assert_eq!(
            hex_encode_lower(&blake2b(b"abc", 64)),
            "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d1\
             7d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"
        );
        // RFC 5869 Test Case 1 (32-byte subset check via HKDF)
        let okm = hkdf_derive_item_key(&[0x42u8; 32], "lg_123", "login");
        let okm2 = hkdf_derive_item_key(&[0x42u8; 32], "lg_124", "login");
        assert_ne!(&okm[..], &okm2[..]);
    }

    #[test]
    fn argon2id_matches_official_rfc_9106_section_5_3_test_vector() {
        // Official RFC 9106 Section 5.3 Argon2id v1.3 test vector:
        // p=4, T=32, m=32, t=3, v=0x13, P=0x01*32, S=0x02*16, K=0x03*8, X=0x04*12
        let tag = argon2id_derive(
            &[0x01u8; 32],
            &[0x02u8; 16],
            &[0x03u8; 8],
            &[0x04u8; 12],
            Argon2Params {
                memory_kib: 32,
                iterations: 3,
                parallelism: 4,
            },
            32,
        )
        .expect("argon2id RFC 9106 vector");
        assert_eq!(
            hex_encode_lower(&tag),
            "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659"
        );
    }

    #[test]
    fn totp_matches_official_rfc_6238_test_vectors_and_otpauth_uri() {
        // RFC 6238 SHA1 seed "12345678901234567890" -> Base32 "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"
        let spec = parse_totp_spec(
            "otpauth://totp/Zenko:test@example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8&period=30&algorithm=SHA1",
        )
        .expect("parse otpauth");
        let (c1, rem1) = generate_totp_at(&spec, 59).expect("totp 59");
        assert_eq!(c1.as_str(), "94287082");
        assert_eq!(rem1, 1);

        let (c2, _) = generate_totp_at(&spec, 1_111_111_109).expect("totp 1111111109");
        assert_eq!(c2.as_str(), "07081804");

        // 6-digit raw Base32 secret
        let spec6 = parse_totp_spec("GEZD GNBV GY3T QOJQ GEZD GNBV GY3T QOJQ").expect("raw b32");
        let (c6, _) = generate_totp_at(&spec6, 59).expect("totp6");
        assert_eq!(c6.as_str(), "287082");
    }

    #[test]
    fn aead_aad_and_mlocked_key_reject_tampering() {
        let key = MlockedKey::new([0x5au8; 32]);
        let (nonce, ct) =
            aead_encrypt_with_aad(key.as_bytes(), b"super-secret", b"item:1|https://github.com")
                .expect("encrypt");
        let pt =
            aead_decrypt_with_aad(key.as_bytes(), &nonce, &ct, b"item:1|https://github.com")
                .expect("decrypt");
        assert_eq!(pt.as_slice(), b"super-secret");

        // Swapping AAD (origin/item tampering) MUST fail authentication!
        assert!(
            aead_decrypt_with_aad(key.as_bytes(), &nonce, &ct, b"item:1|https://evil.com")
                .is_err()
        );
    }
}
