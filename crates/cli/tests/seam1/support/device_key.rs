//! The signing device key (ADR 0034; spec "Seam 1": "a signing device key
//! for the API"): an ECDSA P-256 key standing for a paired browser's
//! non-extractable WebCrypto key, and the RFC 9449 DPoP proofs it signs.
//!
//! The fixture pairs [`DeviceKey::fixture`] by default (its session seeded
//! through the store's writer as [`FIXTURE_DEVICE_NAME`]), and
//! `Fixture::http()` signs every request with it: a test that wants an
//! unsigned request asks `Http::unsigned()`, one that wants another device
//! `Http::signed_by(..)`, and one that wants a crafted proof passes its own
//! `dpop` header ([`DeviceKey::proof_with`]).

use agent_flow_schema::push::B64Url;
use agent_flow_schema::routes::{DeviceId, DeviceJwk, JwkCrv, JwkKty};
use agent_flow_schema::vocab::{EpochMs, Line};
use agent_flow_store::instance::Instance;
use agent_flow_store::pairing::{PairedDevice, write_paired_devices};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The name the fixture's own device is paired under.
pub const FIXTURE_DEVICE_NAME: &str = "fixture-phone";

/// The fixture device's private scalar: fixed, so every fixture pairs the
/// same key.
const FIXTURE_SCALAR: [u8; 32] = [
    0x3a, 0x1f, 0x6c, 0x92, 0x0b, 0x4e, 0x77, 0xd5, 0x28, 0x81, 0x9c, 0x13, 0xe6, 0x5a, 0x40, 0xbb,
    0x07, 0xf2, 0x39, 0x64, 0xae, 0x15, 0xc8, 0x5d, 0x91, 0x2e, 0x70, 0x0f, 0xd3, 0x86, 0x4b, 0x19,
];

/// A device's key pair.
#[derive(Clone)]
pub struct DeviceKey {
    key: SigningKey,
}

impl std::fmt::Debug for DeviceKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DeviceKey({})", self.id())
    }
}

impl DeviceKey {
    /// The fixture's own device, paired by default.
    pub fn fixture() -> DeviceKey {
        DeviceKey {
            key: SigningKey::from_slice(&FIXTURE_SCALAR).expect("the fixture's scalar"),
        }
    }

    /// A fresh device, paired with nothing.
    pub fn random() -> DeviceKey {
        loop {
            let mut scalar = [0_u8; 32];
            getrandom::fill(&mut scalar).expect("the system's randomness");
            if let Ok(key) = SigningKey::from_slice(&scalar) {
                return DeviceKey { key };
            }
        }
    }

    /// The public point's coordinates, base64url.
    fn coordinates(&self) -> (String, String) {
        let point = self.key.verifying_key().to_sec1_bytes();
        assert_eq!(point.len(), 65, "an uncompressed P-256 point");
        (
            URL_SAFE_NO_PAD.encode(&point[1..33]),
            URL_SAFE_NO_PAD.encode(&point[33..65]),
        )
    }

    /// The public JWK, as the page sends it.
    pub fn jwk(&self) -> Value {
        let (x, y) = self.coordinates();
        json!({ "kty": "EC", "crv": "P-256", "x": x, "y": y })
    }

    /// The x coordinate, as the JWK carries it.
    pub fn x(&self) -> String {
        self.coordinates().0
    }

    /// The y coordinate, as the JWK carries it.
    pub fn y(&self) -> String {
        self.coordinates().1
    }

    /// The device's id: the JWK's RFC 7638 thumbprint, the SHA-256 of its
    /// required members in lexical order, base64url.
    pub fn id(&self) -> String {
        let (x, y) = self.coordinates();
        let canonical = format!(r#"{{"crv":"P-256","kty":"EC","x":"{x}","y":"{y}"}}"#);
        URL_SAFE_NO_PAD.encode(Sha256::digest(canonical.as_bytes()))
    }

    /// A DPoP proof for `htm` on `htu`, issued at `iat` (seconds), with `jti`.
    pub fn proof(&self, htm: &str, htu: &str, iat: i64, jti: &str) -> String {
        self.proof_with(
            json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": self.jwk() }),
            json!({ "htm": htm, "htu": htu, "iat": iat, "jti": jti }),
        )
    }

    /// A compact JWS of this header and these claims, signed by this key.
    pub fn proof_with(&self, header: Value, claims: Value) -> String {
        let input = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        format!("{input}.{}", self.sign(&input))
    }

    /// The ES256 signature of `input`: r and s, base64url.
    pub fn sign(&self, input: &str) -> String {
        let signature: Signature = self.key.sign(input.as_bytes());
        URL_SAFE_NO_PAD.encode(signature.to_bytes())
    }

    /// Pairs this key alone with the instance as `name`, paired and last
    /// used `now`, through the store's writer (before the daemon starts).
    pub fn seed(&self, instance: &Instance, name: &str, now: EpochMs) {
        let (x, y) = self.coordinates();
        let device = PairedDevice {
            device: DeviceId::try_from(self.id()).expect("a thumbprint is a device id"),
            name: Line::try_from(name).expect("a device name"),
            key: DeviceJwk {
                kty: JwkKty::Ec,
                crv: JwkCrv::P256,
                x: B64Url::try_from(x).expect("base64url"),
                y: B64Url::try_from(y).expect("base64url"),
            },
            paired_at: now,
            last_used: now,
            pushes: false,
        };
        write_paired_devices(instance, &[device]).expect("the pairing sessions are written");
    }
}

/// A fresh `jti`: 16 random bytes, base64url.
pub fn new_jti() -> String {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).expect("the system's randomness");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// The instance's clock now, in epoch milliseconds.
pub fn now_ms(instance: &Instance) -> u64 {
    instance
        .now()
        .expect("the instance's clock")
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_millis()
        .try_into()
        .expect("epoch milliseconds")
}
