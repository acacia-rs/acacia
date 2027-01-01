//! `SessionKeyExchange` (26.4): X25519 and HKDF-SHA256 give each direction its AES key, the session-service digest
//! and the signature over the handshake. The server is peer A, the client peer B.

use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use rsa::rand_core::OsRng;
use x25519_dalek::{PublicKey, StaticSecret};

use crate::frame::Error;

const SALT: [i64; 3] = [3_195_254_534_265_565_831, 8_302_438_179_253_405_948, 6_794_457_759_077_931_664];
/// The DER prefix of an X25519 `SubjectPublicKeyInfo`; the 32 key bytes follow.
const X509_PREFIX: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00];
const DIGEST_BYTES: usize = 25;

/// What both sides know: `SessionCommonInfo` and the peers' names.
#[derive(Debug, Clone)]
pub(crate) struct Handshake<'a> {
    pub protocol: i32,
    pub salt: i64,
    pub authenticate: bool,
    pub server_name: &'a str,
    pub client_name: &'a str,
}

/// One direction's AES-128/CFB8 key and initial vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StreamKey {
    pub key: [u8; 16],
    pub iv: [u8; 16],
}

#[derive(Debug, Clone)]
pub(crate) struct SessionKeys {
    pub to_client: StreamKey,
    pub to_server: StreamKey,
    /// `computeKeysAuthenticationDigest`: the server id the client joins at the session service.
    pub join_digest: String,
    pub signature: [u8; 32],
}

pub(crate) fn new_secret() -> StaticSecret {
    StaticSecret::random_from_rng(OsRng)
}

/// `PublicKey.getEncoded`.
pub(crate) fn encoded_public(secret: &StaticSecret) -> Vec<u8> {
    [&X509_PREFIX[..], PublicKey::from(secret).as_bytes()].concat()
}

fn decode_public(encoded: &[u8]) -> Result<PublicKey, Error> {
    let raw = encoded.strip_prefix(&X509_PREFIX).ok_or_else(|| Error::Crypto("the peer's key isn't X25519".into()))?;
    let raw: [u8; 32] = raw.try_into().map_err(|_| Error::Crypto("bad X25519 key length".into()))?;
    Ok(PublicKey::from(raw))
}

fn hmac(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(&parts.join(&b'+'));
    mac.finalize().into_bytes().into()
}

impl Handshake<'_> {
    /// `createSessionKeys` for the side holding `own`; `server_key` and `client_key` are both peers' encoded keys.
    pub(crate) fn keys(&self, own: &StaticSecret, server_key: &[u8], client_key: &[u8]) -> Result<SessionKeys, Error> {
        let own_key = encoded_public(own);
        let peer = decode_public(if own_key == client_key { server_key } else { client_key })?;
        let shared = own.diffie_hellman(&peer);
        if !shared.was_contributory() {
            return Err(Error::Crypto("the peer's key is a low-order point".into()));
        }
        let salt: Vec<u8> = std::iter::once(self.salt).chain(SALT).flat_map(i64::to_be_bytes).collect();
        let kdf = Hkdf::<Sha256>::new(Some(&salt), shared.as_bytes());
        let peers = format!("a={};b={}", self.server_name, self.client_name);
        let stream = format!("{peers};protocol={}", self.protocol);
        let (to_client, to_server) = (expand(&kdf, "a_to_b;", &stream), expand(&kdf, "b_to_a;", &stream));
        let (authenticate, verify) = (expand(&kdf, "authenticate;", &peers), expand(&kdf, "verify;", &peers));

        let signature = hmac(
            &verify,
            &[
                &self.protocol.to_be_bytes(),
                &self.salt.to_be_bytes(),
                &[if self.authenticate { 1 } else { 2 }],
                self.server_name.as_bytes(),
                server_key,
                self.client_name.as_bytes(),
                client_key,
            ],
        );
        let mut ivs = JavaRandom::new(java_hash(&signature));
        Ok(SessionKeys {
            to_client: StreamKey { key: to_client, iv: ivs.next_16() },
            to_server: StreamKey { key: to_server, iv: ivs.next_16() },
            join_digest: data_encoding::BASE32HEX.encode(&hmac(&authenticate, &[server_key, client_key])[..DIGEST_BYTES]),
            signature,
        })
    }
}

fn expand<const N: usize>(kdf: &Hkdf<Sha256>, label: &str, params: &str) -> [u8; N] {
    let mut out = [0; N];
    kdf.expand_multi_info(&[label.as_bytes(), params.as_bytes()], &mut out).expect("shorter than HKDF's limit");
    out
}

/// `Arrays.hashCode(byte[])`.
fn java_hash(bytes: &[u8]) -> i32 {
    bytes.iter().fold(1, |h: i32, &b| h.wrapping_mul(31).wrapping_add(i32::from(b as i8)))
}

/// `java.util.Random`, for its `nextBytes`.
struct JavaRandom(u64);

impl JavaRandom {
    const MULTIPLIER: u64 = 0x5_DEEC_E66D;
    const MASK: u64 = (1 << 48) - 1;

    fn new(seed: i32) -> Self {
        Self((i64::from(seed) as u64 ^ Self::MULTIPLIER) & Self::MASK)
    }

    fn next_int(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(Self::MULTIPLIER).wrapping_add(11) & Self::MASK;
        (self.0 >> 16) as i32
    }

    fn next_16(&mut self) -> [u8; 16] {
        let mut out = [0; 16];
        out.chunks_exact_mut(4).for_each(|c| c.copy_from_slice(&self.next_int().to_le_bytes()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handshake() -> Handshake<'static> {
        Handshake { protocol: 779, salt: -5, authenticate: true, server_name: "", client_name: "Bob" }
    }

    #[test]
    fn both_sides_derive_the_same_keys() {
        let (server, client) = (new_secret(), new_secret());
        let (a, b) = (encoded_public(&server), encoded_public(&client));
        let (s, c) = (handshake().keys(&server, &a, &b).unwrap(), handshake().keys(&client, &a, &b).unwrap());
        assert_eq!((s.to_client, s.to_server, s.signature), (c.to_client, c.to_server, c.signature));
        assert_eq!(s.join_digest, c.join_digest);
        assert_eq!(s.join_digest.len(), 40);
        assert_ne!(s.to_client, s.to_server);
    }

    #[test]
    fn java_random_bytes_match_java() {
        // `new Random(42).nextInt()` is -1170105035, then 234785527.
        let mut random = JavaRandom::new(42);
        assert_eq!([random.next_int(), random.next_int()], [-1_170_105_035, 234_785_527]);
        assert_eq!(java_hash(&[1, 0xff]), 31 * (31 + 1) - 1);
    }

    #[test]
    fn other_keys_are_refused() {
        let own = new_secret();
        assert!(handshake().keys(&own, &[0; 44], &encoded_public(&own)).is_err());
    }
}
