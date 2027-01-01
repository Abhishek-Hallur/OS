//! Cryptographic services & `no_std` `rustls` `CryptoProvider` built strictly
//! on permissive RustCrypto & dalek crates (zero custom cryptography).
#![allow(dead_code)]
extern crate alloc;

use alloc::boxed::Box;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;

use aes_gcm::aead::{AeadInPlace, KeyInit};
use aes_gcm::{Aes128Gcm, Aes256Gcm};
use chacha20poly1305::ChaCha20Poly1305;
use ed25519_dalek::{Signature, Signer as _, SigningKey as DalekSigningKey, VerifyingKey};
use hmac::Mac;
use rustls::crypto::cipher::{
    make_tls12_aad, AeadKey, InboundOpaqueMessage, InboundPlainMessage, Iv, KeyBlockShape,
    MessageDecrypter, MessageEncrypter, Nonce, OutboundOpaqueMessage, OutboundPlainMessage,
    PrefixedPayload, Tls12AeadAlgorithm, UnsupportedOperationError, NONCE_LEN,
};
use rustls::crypto::hash::{Context as HashContext, Hash, HashAlgorithm, Output as HashOutput};
use rustls::crypto::hmac::{Hmac, Key as HmacKey, Tag as HmacTag};
use rustls::crypto::tls12::PrfUsingHmac;
use rustls::crypto::{
    ActiveKeyExchange, CryptoProvider, GetRandomFailed, KeyExchangeAlgorithm, KeyProvider,
    SecureRandom, SharedSecret, SupportedKxGroup, WebPkiSupportedAlgorithms,
};
use rustls::sign::{Signer, SigningKey};
use rustls::time_provider::TimeProvider;
use rustls::{
    CipherSuite, CipherSuiteCommon, ConnectionTrafficSecrets, Error, NamedGroup,
    SignatureAlgorithm, SignatureScheme, SupportedCipherSuite, Tls12CipherSuite,
};

const MAX_FRAGMENT_LEN: usize = 16384;
use rustls_pki_types::{
    alg_id, AlgorithmIdentifier, InvalidSignature, PrivateKeyDer, SignatureVerificationAlgorithm,
    UnixTime,
};
use sha2::{Digest, Sha256, Sha384};
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret as X25519StaticSecret};
use zeroize::Zeroize;

static ENTROPY_COUNTER: AtomicU64 = AtomicU64::new(1);

#[inline]
fn has_rdrand() -> bool {
    let leaf1 = core::arch::x86_64::__cpuid(1);
    (leaf1.ecx & (1 << 30)) != 0
}

#[inline]
fn read_hw_word() -> u64 {
    let tsc = unsafe { core::arch::x86_64::_rdtsc() };
    let tick = crate::hal::ticks();
    let seq = ENTROPY_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut rd = 0u64;
    if has_rdrand() {
        for _ in 0..8 {
            let mut ok: u8;
            unsafe {
                core::arch::asm!(
                    "rdrand {0}; setc {1}",
                    out(reg) rd,
                    out(reg_byte) ok,
                );
            }
            if ok != 0 {
                break;
            }
        }
    }
    tsc ^ tick.rotate_left(19) ^ seq.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ rd
}

/// Fill `buf` using hardware entropy (`RDTSC`, PIT ticks, CPUID-guarded `RDRAND`)
/// conditioned through `sha2::Sha256`.
pub fn fill_random(buf: &mut [u8]) {
    let mut seed = [0u8; 32];
    for chunk in seed.chunks_exact_mut(8) {
        chunk.copy_from_slice(&read_hw_word().to_le_bytes());
    }
    let mut offset = 0usize;
    let mut block_idx = 0u64;
    while offset < buf.len() {
        let mut h = Sha256::new();
        h.update(seed);
        h.update(block_idx.to_le_bytes());
        h.update(read_hw_word().to_le_bytes());
        let out = h.finalize();
        let take = (buf.len() - offset).min(out.len());
        buf[offset..offset + take].copy_from_slice(&out[..take]);
        offset += take;
        block_idx += 1;
    }
    seed.zeroize();
}

#[derive(Debug)]
struct LumaRandom;

impl SecureRandom for LumaRandom {
    fn fill(&self, buf: &mut [u8]) -> Result<(), GetRandomFailed> {
        fill_random(buf);
        Ok(())
    }
}

#[derive(Debug)]
pub struct LumaTimeProvider;

impl TimeProvider for LumaTimeProvider {
    fn current_time(&self) -> Option<UnixTime> {
        // 2027-01-01T00:00:00Z + monotonic boot seconds
        let secs = 1_798_761_600u64.saturating_add(crate::hal::ticks() / 100);
        Some(UnixTime::since_unix_epoch(Duration::from_secs(secs)))
    }
}

// --- Hashing (`sha2`) ---

struct Sha256Hash;
struct Sha384Hash;

#[derive(Clone)]
struct Sha256Ctx(Sha256);

#[derive(Clone)]
struct Sha384Ctx(Sha384);

impl Hash for Sha256Hash {
    fn start(&self) -> Box<dyn HashContext> {
        Box::new(Sha256Ctx(Sha256::new()))
    }
    fn hash(&self, data: &[u8]) -> HashOutput {
        HashOutput::new(&Sha256::digest(data))
    }
    fn output_len(&self) -> usize {
        32
    }
    fn algorithm(&self) -> HashAlgorithm {
        HashAlgorithm::SHA256
    }
}

impl HashContext for Sha256Ctx {
    fn fork_finish(&self) -> HashOutput {
        HashOutput::new(&self.0.clone().finalize())
    }
    fn fork(&self) -> Box<dyn HashContext> {
        Box::new(self.clone())
    }
    fn finish(self: Box<Self>) -> HashOutput {
        HashOutput::new(&self.0.finalize())
    }
    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }
}

impl Hash for Sha384Hash {
    fn start(&self) -> Box<dyn HashContext> {
        Box::new(Sha384Ctx(Sha384::new()))
    }
    fn hash(&self, data: &[u8]) -> HashOutput {
        HashOutput::new(&Sha384::digest(data))
    }
    fn output_len(&self) -> usize {
        48
    }
    fn algorithm(&self) -> HashAlgorithm {
        HashAlgorithm::SHA384
    }
}

impl HashContext for Sha384Ctx {
    fn fork_finish(&self) -> HashOutput {
        HashOutput::new(&self.0.clone().finalize())
    }
    fn fork(&self) -> Box<dyn HashContext> {
        Box::new(self.clone())
    }
    fn finish(self: Box<Self>) -> HashOutput {
        HashOutput::new(&self.0.finalize())
    }
    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }
}

// --- HMAC (`hmac` + `sha2`) ---

struct HmacSha256;
struct HmacSha384;

struct HmacSha256Key(Vec<u8>);
struct HmacSha384Key(Vec<u8>);

impl Drop for HmacSha256Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Drop for HmacSha384Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Hmac for HmacSha256 {
    fn with_key(&self, key: &[u8]) -> Box<dyn HmacKey> {
        Box::new(HmacSha256Key(key.to_vec()))
    }
    fn hash_output_len(&self) -> usize {
        32
    }
}

impl HmacKey for HmacSha256Key {
    fn sign_concat(&self, first: &[u8], middle: &[&[u8]], last: &[u8]) -> HmacTag {
        let mut mac = <hmac::Hmac<Sha256> as Mac>::new_from_slice(&self.0).unwrap();
        mac.update(first);
        for part in middle {
            mac.update(part);
        }
        mac.update(last);
        HmacTag::new(&mac.finalize().into_bytes())
    }
    fn tag_len(&self) -> usize {
        32
    }
}

impl Hmac for HmacSha384 {
    fn with_key(&self, key: &[u8]) -> Box<dyn HmacKey> {
        Box::new(HmacSha384Key(key.to_vec()))
    }
    fn hash_output_len(&self) -> usize {
        48
    }
}

impl HmacKey for HmacSha384Key {
    fn sign_concat(&self, first: &[u8], middle: &[&[u8]], last: &[u8]) -> HmacTag {
        let mut mac = <hmac::Hmac<Sha384> as Mac>::new_from_slice(&self.0).unwrap();
        mac.update(first);
        for part in middle {
            mac.update(part);
        }
        mac.update(last);
        HmacTag::new(&mac.finalize().into_bytes())
    }
    fn tag_len(&self) -> usize {
        48
    }
}

// --- Key Exchange (`x25519-dalek`) ---

#[derive(Debug)]
struct X25519Kx;

struct X25519Active {
    secret: X25519StaticSecret,
    pub_bytes: [u8; 32],
}

impl SupportedKxGroup for X25519Kx {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let mut raw = [0u8; 32];
        fill_random(&mut raw);
        let secret = X25519StaticSecret::from(raw);
        raw.zeroize();
        let pub_bytes = X25519PublicKey::from(&secret).to_bytes();
        Ok(Box::new(X25519Active { secret, pub_bytes }))
    }
    fn name(&self) -> NamedGroup {
        NamedGroup::X25519
    }
}

impl ActiveKeyExchange for X25519Active {
    fn complete(self: Box<Self>, peer_pub_key: &[u8]) -> Result<SharedSecret, Error> {
        let peer_bytes: [u8; 32] = peer_pub_key
            .try_into()
            .map_err(|_| Error::from(rustls::PeerMisbehaved::InvalidKeyShare))?;
        let shared = self
            .secret
            .diffie_hellman(&X25519PublicKey::from(peer_bytes));
        if !shared.was_contributory() {
            return Err(Error::from(rustls::PeerMisbehaved::InvalidKeyShare));
        }
        Ok(SharedSecret::from(shared.as_bytes().as_slice()))
    }
    fn pub_key(&self) -> &[u8] {
        &self.pub_bytes
    }
    fn group(&self) -> NamedGroup {
        NamedGroup::X25519
    }
}

// --- TLS 1.2 AEAD (`aes-gcm` & `chacha20poly1305`) ---

const GCM_EXPLICIT_NONCE_LEN: usize = 8;
const TAG_LEN: usize = 16;
const GCM_OVERHEAD: usize = GCM_EXPLICIT_NONCE_LEN + TAG_LEN;

enum GcmVariant {
    Aes128,
    Aes256,
}

struct GcmAlg(GcmVariant);

enum GcmKey {
    Aes128(Aes128Gcm),
    Aes256(Aes256Gcm),
}

struct GcmEnc {
    key: GcmKey,
    iv: Iv,
}

struct GcmDec {
    key: GcmKey,
    salt: [u8; 4],
}

fn gcm_iv(write_iv: &[u8], explicit: &[u8]) -> Iv {
    let mut iv = [0u8; NONCE_LEN];
    iv[..4].copy_from_slice(write_iv);
    iv[4..].copy_from_slice(explicit);
    Iv::new(iv)
}

impl Tls12AeadAlgorithm for GcmAlg {
    fn encrypter(&self, key: AeadKey, iv: &[u8], extra: &[u8]) -> Box<dyn MessageEncrypter> {
        let gkey = match self.0 {
            GcmVariant::Aes128 => GcmKey::Aes128(Aes128Gcm::new_from_slice(key.as_ref()).unwrap()),
            GcmVariant::Aes256 => GcmKey::Aes256(Aes256Gcm::new_from_slice(key.as_ref()).unwrap()),
        };
        Box::new(GcmEnc {
            key: gkey,
            iv: gcm_iv(iv, extra),
        })
    }

    fn decrypter(&self, key: AeadKey, iv: &[u8]) -> Box<dyn MessageDecrypter> {
        let gkey = match self.0 {
            GcmVariant::Aes128 => GcmKey::Aes128(Aes128Gcm::new_from_slice(key.as_ref()).unwrap()),
            GcmVariant::Aes256 => GcmKey::Aes256(Aes256Gcm::new_from_slice(key.as_ref()).unwrap()),
        };
        let mut salt = [0u8; 4];
        salt.copy_from_slice(iv);
        Box::new(GcmDec { key: gkey, salt })
    }

    fn key_block_shape(&self) -> KeyBlockShape {
        KeyBlockShape {
            enc_key_len: match self.0 {
                GcmVariant::Aes128 => 16,
                GcmVariant::Aes256 => 32,
            },
            fixed_iv_len: 4,
            explicit_nonce_len: GCM_EXPLICIT_NONCE_LEN,
        }
    }

    fn extract_keys(
        &self,
        key: AeadKey,
        iv: &[u8],
        explicit: &[u8],
    ) -> Result<ConnectionTrafficSecrets, UnsupportedOperationError> {
        let iv = gcm_iv(iv, explicit);
        Ok(match self.0 {
            GcmVariant::Aes128 => ConnectionTrafficSecrets::Aes128Gcm { key, iv },
            GcmVariant::Aes256 => ConnectionTrafficSecrets::Aes256Gcm { key, iv },
        })
    }
}

impl MessageEncrypter for GcmEnc {
    fn encrypt(
        &mut self,
        msg: OutboundPlainMessage<'_>,
        seq: u64,
    ) -> Result<OutboundOpaqueMessage, Error> {
        let total_len = self.encrypted_payload_len(msg.payload.len());
        let mut payload = PrefixedPayload::with_capacity(total_len);
        let nonce = Nonce::new(&self.iv, seq).0;
        let aad = make_tls12_aad(seq, msg.typ, msg.version, msg.payload.len());
        payload.extend_from_slice(&nonce[4..]);
        payload.extend_from_chunks(&msg.payload);
        let pt = &mut payload.as_mut()[GCM_EXPLICIT_NONCE_LEN..];
        let tag = match &self.key {
            GcmKey::Aes128(c) => c
                .encrypt_in_place_detached((&nonce).into(), &aad, pt)
                .map_err(|_| Error::EncryptError)?,
            GcmKey::Aes256(c) => c
                .encrypt_in_place_detached((&nonce).into(), &aad, pt)
                .map_err(|_| Error::EncryptError)?,
        };
        payload.extend_from_slice(tag.as_slice());
        Ok(OutboundOpaqueMessage::new(msg.typ, msg.version, payload))
    }

    fn encrypted_payload_len(&self, payload_len: usize) -> usize {
        payload_len + GCM_OVERHEAD
    }
}

impl MessageDecrypter for GcmDec {
    fn decrypt<'a>(
        &mut self,
        mut msg: InboundOpaqueMessage<'a>,
        seq: u64,
    ) -> Result<InboundPlainMessage<'a>, Error> {
        let len = msg.payload.len();
        if len < GCM_OVERHEAD {
            return Err(Error::DecryptError);
        }
        let mut nonce = [0u8; NONCE_LEN];
        nonce[..4].copy_from_slice(&self.salt);
        nonce[4..].copy_from_slice(&msg.payload[..GCM_EXPLICIT_NONCE_LEN]);
        let plain_len = len - GCM_OVERHEAD;
        let aad = make_tls12_aad(seq, msg.typ, msg.version, plain_len);
        let (ct, tag_slice) = msg.payload[GCM_EXPLICIT_NONCE_LEN..].split_at_mut(plain_len);
        let tag: [u8; TAG_LEN] = tag_slice.try_into().map_err(|_| Error::DecryptError)?;
        match &self.key {
            GcmKey::Aes128(c) => c
                .decrypt_in_place_detached((&nonce).into(), &aad, ct, (&tag).into())
                .map_err(|_| Error::DecryptError)?,
            GcmKey::Aes256(c) => c
                .decrypt_in_place_detached((&nonce).into(), &aad, ct, (&tag).into())
                .map_err(|_| Error::DecryptError)?,
        }
        if plain_len > MAX_FRAGMENT_LEN {
            return Err(Error::PeerSentOversizedRecord);
        }
        Ok(msg.into_plain_message_range(GCM_EXPLICIT_NONCE_LEN..GCM_EXPLICIT_NONCE_LEN + plain_len))
    }
}

struct ChaChaAlg;
struct ChaChaEnc {
    key: ChaCha20Poly1305,
    iv: Iv,
}
struct ChaChaDec {
    key: ChaCha20Poly1305,
    iv: Iv,
}

impl Tls12AeadAlgorithm for ChaChaAlg {
    fn encrypter(&self, key: AeadKey, iv: &[u8], _: &[u8]) -> Box<dyn MessageEncrypter> {
        Box::new(ChaChaEnc {
            key: ChaCha20Poly1305::new_from_slice(key.as_ref()).unwrap(),
            iv: Iv::copy(iv),
        })
    }

    fn decrypter(&self, key: AeadKey, iv: &[u8]) -> Box<dyn MessageDecrypter> {
        Box::new(ChaChaDec {
            key: ChaCha20Poly1305::new_from_slice(key.as_ref()).unwrap(),
            iv: Iv::copy(iv),
        })
    }

    fn key_block_shape(&self) -> KeyBlockShape {
        KeyBlockShape {
            enc_key_len: 32,
            fixed_iv_len: NONCE_LEN,
            explicit_nonce_len: 0,
        }
    }

    fn extract_keys(
        &self,
        key: AeadKey,
        iv: &[u8],
        _: &[u8],
    ) -> Result<ConnectionTrafficSecrets, UnsupportedOperationError> {
        Ok(ConnectionTrafficSecrets::Chacha20Poly1305 {
            key,
            iv: Iv::copy(iv),
        })
    }
}

impl MessageEncrypter for ChaChaEnc {
    fn encrypt(
        &mut self,
        msg: OutboundPlainMessage<'_>,
        seq: u64,
    ) -> Result<OutboundOpaqueMessage, Error> {
        let total_len = self.encrypted_payload_len(msg.payload.len());
        let mut payload = PrefixedPayload::with_capacity(total_len);
        let nonce = Nonce::new(&self.iv, seq).0;
        let aad = make_tls12_aad(seq, msg.typ, msg.version, msg.payload.len());
        payload.extend_from_chunks(&msg.payload);
        let tag = self
            .key
            .encrypt_in_place_detached((&nonce).into(), &aad, payload.as_mut())
            .map_err(|_| Error::EncryptError)?;
        payload.extend_from_slice(tag.as_slice());
        Ok(OutboundOpaqueMessage::new(msg.typ, msg.version, payload))
    }

    fn encrypted_payload_len(&self, payload_len: usize) -> usize {
        payload_len + TAG_LEN
    }
}

impl MessageDecrypter for ChaChaDec {
    fn decrypt<'a>(
        &mut self,
        mut msg: InboundOpaqueMessage<'a>,
        seq: u64,
    ) -> Result<InboundPlainMessage<'a>, Error> {
        let len = msg.payload.len();
        if len < TAG_LEN {
            return Err(Error::DecryptError);
        }
        let nonce = Nonce::new(&self.iv, seq).0;
        let plain_len = len - TAG_LEN;
        let aad = make_tls12_aad(seq, msg.typ, msg.version, plain_len);
        let (ct, tag_slice) = msg.payload.split_at_mut(plain_len);
        let tag: [u8; TAG_LEN] = tag_slice.try_into().map_err(|_| Error::DecryptError)?;
        self.key
            .decrypt_in_place_detached((&nonce).into(), &aad, ct, (&tag).into())
            .map_err(|_| Error::DecryptError)?;
        if plain_len > MAX_FRAGMENT_LEN {
            return Err(Error::PeerSentOversizedRecord);
        }
        Ok(msg.into_plain_message_range(0..plain_len))
    }
}

// --- Ed25519 Signing & Verification (`ed25519-dalek`) ---

#[derive(Debug)]
struct Ed25519Verify;

impl SignatureVerificationAlgorithm for Ed25519Verify {
    fn verify_signature(
        &self,
        public_key: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> Result<(), InvalidSignature> {
        let pk_bytes: [u8; 32] = public_key.try_into().map_err(|_| InvalidSignature)?;
        let sig_bytes: [u8; 64] = signature.try_into().map_err(|_| InvalidSignature)?;
        let vk = VerifyingKey::from_bytes(&pk_bytes).map_err(|_| InvalidSignature)?;
        let sig = Signature::from_bytes(&sig_bytes);
        vk.verify_strict(message, &sig).map_err(|_| InvalidSignature)
    }

    fn public_key_alg_id(&self) -> AlgorithmIdentifier {
        alg_id::ED25519
    }

    fn signature_alg_id(&self) -> AlgorithmIdentifier {
        alg_id::ED25519
    }
}

#[derive(Clone)]
struct Ed25519Key(DalekSigningKey);

impl fmt::Debug for Ed25519Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Ed25519Key(..)")
    }
}

impl SigningKey for Ed25519Key {
    fn choose_scheme(&self, offered: &[SignatureScheme]) -> Option<Box<dyn Signer>> {
        if offered.contains(&SignatureScheme::ED25519) {
            Some(Box::new(self.clone()))
        } else {
            None
        }
    }

    fn algorithm(&self) -> SignatureAlgorithm {
        SignatureAlgorithm::ED25519
    }
}

impl Signer for Ed25519Key {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, Error> {
        Ok(self.0.sign(message).to_bytes().to_vec())
    }

    fn scheme(&self) -> SignatureScheme {
        SignatureScheme::ED25519
    }
}

#[derive(Debug)]
struct LumaKeyProvider;

// RFC 8410 PKCS#8 v1 Ed25519 prefix: 30 2e 02 01 00 30 05 06 03 2b 65 70 04 22 04 20
const PKCS8_ED25519_PREFIX: &[u8] = &[
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

impl KeyProvider for LumaKeyProvider {
    fn load_private_key(
        &self,
        key_der: PrivateKeyDer<'static>,
    ) -> Result<Arc<dyn SigningKey>, Error> {
        let bytes = key_der.secret_der();
        if bytes.len() == 48 && bytes.starts_with(PKCS8_ED25519_PREFIX) {
            let seed: [u8; 32] = bytes[16..48].try_into().unwrap();
            return Ok(Arc::new(Ed25519Key(DalekSigningKey::from_bytes(&seed))));
        }
        Err(Error::General(alloc::string::String::from(
            "unsupported private key format",
        )))
    }
}

// --- Cipher Suites & Provider ---

static TLS12_ED25519_SCHEMES: &[SignatureScheme] = &[SignatureScheme::ED25519];

static TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256: SupportedCipherSuite =
    SupportedCipherSuite::Tls12(&Tls12CipherSuite {
        common: CipherSuiteCommon {
            suite: CipherSuite::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
            hash_provider: &Sha256Hash,
            confidentiality_limit: u64::MAX,
        },
        kx: KeyExchangeAlgorithm::ECDHE,
        sign: TLS12_ED25519_SCHEMES,
        aead_alg: &ChaChaAlg,
        prf_provider: &PrfUsingHmac(&HmacSha256),
    });

static TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256: SupportedCipherSuite =
    SupportedCipherSuite::Tls12(&Tls12CipherSuite {
        common: CipherSuiteCommon {
            suite: CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
            hash_provider: &Sha256Hash,
            confidentiality_limit: 1 << 24,
        },
        kx: KeyExchangeAlgorithm::ECDHE,
        sign: TLS12_ED25519_SCHEMES,
        aead_alg: &GcmAlg(GcmVariant::Aes128),
        prf_provider: &PrfUsingHmac(&HmacSha256),
    });

static TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384: SupportedCipherSuite =
    SupportedCipherSuite::Tls12(&Tls12CipherSuite {
        common: CipherSuiteCommon {
            suite: CipherSuite::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
            hash_provider: &Sha384Hash,
            confidentiality_limit: 1 << 24,
        },
        kx: KeyExchangeAlgorithm::ECDHE,
        sign: TLS12_ED25519_SCHEMES,
        aead_alg: &GcmAlg(GcmVariant::Aes256),
        prf_provider: &PrfUsingHmac(&HmacSha384),
    });

static SUPPORTED_SIG_ALGS: WebPkiSupportedAlgorithms = WebPkiSupportedAlgorithms {
    all: &[&Ed25519Verify],
    mapping: &[(SignatureScheme::ED25519, &[&Ed25519Verify])],
};

pub fn provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: alloc::vec![
            TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
            TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
            TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
        ],
        kx_groups: alloc::vec![&X25519Kx],
        signature_verification_algorithms: SUPPORTED_SIG_ALGS,
        secure_random: &LumaRandom,
        key_provider: &LumaKeyProvider,
    }
}

#[cfg(user_probe)]
fn der_tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + body.len());
    out.push(tag);
    let len = body.len();
    if len < 128 {
        out.push(len as u8);
    } else if len <= 255 {
        out.push(0x81);
        out.push(len as u8);
    } else {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push((len & 0xff) as u8);
    }
    out.extend_from_slice(body);
    out
}

#[cfg(user_probe)]
fn build_x509_cert(
    serial: u8,
    issuer_cn: &[u8],
    subject_cn: &[u8],
    subject_pk: &[u8; 32],
    issuer_sk: &DalekSigningKey,
    is_ca: bool,
) -> Vec<u8> {
    let alg_ed25519 = der_tlv(0x30, &[0x06, 0x03, 0x2b, 0x65, 0x70]);
    let mk_name = |cn: &[u8]| -> Vec<u8> {
        let mut attr = Vec::new();
        attr.extend_from_slice(&[0x06, 0x03, 0x55, 0x04, 0x03]);
        attr.extend_from_slice(&der_tlv(0x0c, cn));
        der_tlv(0x30, &der_tlv(0x31, &der_tlv(0x30, &attr)))
    };
    let issuer = mk_name(issuer_cn);
    let subject = mk_name(subject_cn);

    let mut validity_body = Vec::new();
    validity_body.extend_from_slice(&der_tlv(0x17, b"200101000000Z"));
    validity_body.extend_from_slice(&der_tlv(0x17, b"350101000000Z"));
    let validity = der_tlv(0x30, &validity_body);

    let mut spki_bits = Vec::with_capacity(33);
    spki_bits.push(0);
    spki_bits.extend_from_slice(subject_pk);
    let mut spki_body = alg_ed25519.clone();
    spki_body.extend_from_slice(&der_tlv(0x03, &spki_bits));
    let spki = der_tlv(0x30, &spki_body);

    let mut exts_seq = Vec::new();
    if is_ca {
        let bc_val = der_tlv(0x30, &[0x01, 0x01, 0xff]);
        let mut bc_ext = Vec::new();
        bc_ext.extend_from_slice(&[0x06, 0x03, 0x55, 0x1d, 0x13, 0x01, 0x01, 0xff]);
        bc_ext.extend_from_slice(&der_tlv(0x04, &bc_val));
        exts_seq.extend_from_slice(&der_tlv(0x30, &bc_ext));
    } else {
        let san_val = der_tlv(0x30, &der_tlv(0x82, subject_cn));
        let mut san_ext = Vec::new();
        san_ext.extend_from_slice(&[0x06, 0x03, 0x55, 0x1d, 0x11]);
        san_ext.extend_from_slice(&der_tlv(0x04, &san_val));
        exts_seq.extend_from_slice(&der_tlv(0x30, &san_ext));

        let eku_val = der_tlv(0x30, &[0x06, 0x08, 0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x01]);
        let mut eku_ext = Vec::new();
        eku_ext.extend_from_slice(&[0x06, 0x03, 0x55, 0x1d, 0x25]);
        eku_ext.extend_from_slice(&der_tlv(0x04, &eku_val));
        exts_seq.extend_from_slice(&der_tlv(0x30, &eku_ext));
    }
    let exts = der_tlv(0xa3, &der_tlv(0x30, &exts_seq));

    let mut tbs_body = Vec::new();
    tbs_body.extend_from_slice(&[0xa0, 0x03, 0x02, 0x01, 0x02]); // v3
    tbs_body.extend_from_slice(&[0x02, 0x01, serial]);
    tbs_body.extend_from_slice(&alg_ed25519);
    tbs_body.extend_from_slice(&issuer);
    tbs_body.extend_from_slice(&validity);
    tbs_body.extend_from_slice(&subject);
    tbs_body.extend_from_slice(&spki);
    tbs_body.extend_from_slice(&exts);
    let tbs = der_tlv(0x30, &tbs_body);

    let sig = issuer_sk.sign(&tbs).to_bytes();
    let mut sig_bits = Vec::with_capacity(65);
    sig_bits.push(0);
    sig_bits.extend_from_slice(&sig);

    let mut cert_body = tbs;
    cert_body.extend_from_slice(&alg_ed25519);
    cert_body.extend_from_slice(&der_tlv(0x03, &sig_bits));
    der_tlv(0x30, &cert_body)
}

#[cfg(user_probe)]
fn handle_unbuffered_status<'c, 'i, Data>(
    status: rustls::unbuffered::UnbufferedStatus<'c, 'i, Data>,
    out_buf: &mut Vec<u8>,
    app_out: Option<&[u8]>,
    app_in: &mut Vec<u8>,
) -> Result<(usize, bool), Error> {
    use rustls::unbuffered::ConnectionState;
    let mut wrote_app = false;
    let mut temp = [0u8; 4096];
    let discard = status.discard;
    let state = status.state?;
    match state {
        ConnectionState::ReadTraffic(mut rt) => {
            while let Some(res) = rt.next_record() {
                let rec = res?;
                app_in.extend_from_slice(rec.payload);
            }
        }
        ConnectionState::EncodeTlsData(mut enc) => {
            let n = enc.encode(&mut temp).expect("encode tls data");
            out_buf.extend_from_slice(&temp[..n]);
        }
        ConnectionState::TransmitTlsData(tx) => {
            tx.done();
        }
        ConnectionState::WriteTraffic(mut wt) => {
            if let Some(msg) = app_out {
                let n = wt.encrypt(msg, &mut temp).expect("encrypt tls data");
                out_buf.extend_from_slice(&temp[..n]);
                wrote_app = true;
            }
        }
        ConnectionState::BlockedHandshake | ConnectionState::PeerClosed | ConnectionState::Closed => {}
        _ => {}
    }
    Ok((discard, wrote_app))
}

#[cfg(user_probe)]
pub fn tests() {
    use rustls::client::UnbufferedClientConnection;
    use rustls::server::UnbufferedServerConnection;
    use rustls::version::TLS12;
    use rustls::{ClientConfig, RootCertStore, ServerConfig};
    use rustls_pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName};

    // 1. NIST SHA-256 vector ("abc")
    let digest = Sha256::digest(b"abc");
    let expected: [u8; 32] = [
        0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22,
        0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00,
        0x15, 0xad,
    ];
    assert_eq!(digest.as_slice(), &expected);

    // 2. Ed25519 sign / verify / tamper rejection
    let seed = [0x42u8; 32];
    let sk = DalekSigningKey::from_bytes(&seed);
    let vk = sk.verifying_key();
    let msg = b"luma-ed25519-verify";
    let sig = sk.sign(msg);
    assert!(vk.verify_strict(msg, &sig).is_ok());
    let mut bad_msg = *msg;
    bad_msg[0] ^= 1;
    assert!(vk.verify_strict(&bad_msg, &sig).is_err());

    // 3. Full in-memory TLS 1.2 handshake + encrypted roundtrip + tamper rejection
    let ca_sk = DalekSigningKey::from_bytes(&[0x11u8; 32]);
    let ca_pk = ca_sk.verifying_key().to_bytes();
    let leaf_pk = vk.to_bytes();
    let ca_cert = CertificateDer::from(build_x509_cert(
        1,
        b"Luma Root CA",
        b"Luma Root CA",
        &ca_pk,
        &ca_sk,
        true,
    ));
    let leaf_cert = CertificateDer::from(build_x509_cert(
        2,
        b"Luma Root CA",
        b"localhost",
        &leaf_pk,
        &ca_sk,
        false,
    ));
    let mut pkcs8 = Vec::with_capacity(48);
    pkcs8.extend_from_slice(PKCS8_ED25519_PREFIX);
    pkcs8.extend_from_slice(&seed);
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pkcs8));

    let prov = Arc::new(provider());
    let time = Arc::new(LumaTimeProvider);

    let mut roots = RootCertStore::empty();
    roots.add(ca_cert).unwrap();

    let server_cfg = Arc::new(
        ServerConfig::builder_with_details(prov.clone(), time.clone())
            .with_protocol_versions(&[&TLS12])
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(alloc::vec![leaf_cert], key)
            .unwrap(),
    );

    let client_cfg = Arc::new(
        ClientConfig::builder_with_details(prov, time)
            .with_protocol_versions(&[&TLS12])
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth(),
    );

    let server_name = ServerName::try_from("localhost").unwrap();
    let mut client = UnbufferedClientConnection::new(client_cfg, server_name).unwrap();
    let mut server = UnbufferedServerConnection::new(server_cfg).unwrap();

    let mut c2s = Vec::new();
    let mut s2c = Vec::new();
    let mut client_rx = Vec::new();
    let mut server_rx = Vec::new();
    let mut client_sent = false;
    let mut server_sent = false;

    for _ in 0..64 {
        let app_c = if !client_sent {
            Some(b"luma-tls-ok".as_slice())
        } else {
            None
        };
        let (discard_c, c_wrote) = {
            let status = client.process_tls_records(s2c.as_mut_slice());
            handle_unbuffered_status(status, &mut c2s, app_c, &mut client_rx)
                .expect("client step failed")
        };
        if discard_c > 0 {
            s2c.drain(..discard_c);
        }
        if c_wrote {
            client_sent = true;
        }
        let app_s = if !server_sent && server_rx == b"luma-tls-ok" {
            Some(b"luma-tls-ack".as_slice())
        } else {
            None
        };
        let (discard_s, s_wrote) = {
            let status = server.process_tls_records(c2s.as_mut_slice());
            handle_unbuffered_status(status, &mut s2c, app_s, &mut server_rx)
                .expect("server step failed")
        };
        if discard_s > 0 {
            c2s.drain(..discard_s);
        }
        if s_wrote {
            server_sent = true;
        }
        if server_rx == b"luma-tls-ok" && client_rx == b"luma-tls-ack" {
            break;
        }
    }

    assert_eq!(server_rx.as_slice(), b"luma-tls-ok");
    assert_eq!(client_rx.as_slice(), b"luma-tls-ack");

    // Verify tampered encrypted TLS record is rejected
    let mut forged = Vec::new();
    let (discard_c, wrote) = {
        let status = client.process_tls_records(s2c.as_mut_slice());
        handle_unbuffered_status(status, &mut forged, Some(b"tamper-test"), &mut client_rx)
            .expect("client encrypt failed")
    };
    if discard_c > 0 {
        s2c.drain(..discard_c);
    }
    assert!(wrote && forged.len() > 10);
    let last = forged.len() - 1;
    forged[last] ^= 0x55;
    let mut dummy = Vec::new();
    let res = {
        let status = server.process_tls_records(forged.as_mut_slice());
        handle_unbuffered_status(status, &mut s2c, None, &mut dummy)
    };
    assert!(res.is_err(), "tampered TLS record must be rejected");

    crate::hal::log("CRYPTO_OK\n");
}
