use alice_ephemeris::time::Timestamp;
use alice_sign::signature::{KeyPair, PUBLIC_KEY_LENGTH, SIGNATURE_LENGTH};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::tier::Tier;

#[derive(Debug, Serialize, Deserialize)]
pub struct LicensePayload {
    pub tier: Tier,
    pub user_id: String,
    pub issued_at: Timestamp,
    pub expires_at: Timestamp,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LicenseKey {
    pub payload: LicensePayload,
    pub signature: Vec<u8>,
    /// The payload bytes the signature covers, exactly as issued or as received
    /// (empty for a key built by hand, which then verifies against nothing)
    #[serde(skip)]
    pub signed_payload: Vec<u8>,
}

/// The wire form of a key: the payload is kept as the bytes it arrived as
#[derive(Serialize, Deserialize)]
struct LicenseKeyWire<'a> {
    #[serde(borrow)]
    payload: &'a serde_json::value::RawValue,
    signature: Vec<u8>,
}

/// ライセンス発行者（サーバー側 / CLI で使用）
pub struct LicenseIssuer {
    /// RFC 8032 secret seed, wiped when the issuer is dropped
    seed: Zeroizing<[u8; 32]>,
    keys: KeyPair,
}

impl LicenseIssuer {
    /// 新しい鍵ペアを生成 (seed は OS の CSPRNG から alice-crypto 経由で取る)
    ///
    /// # Errors
    /// OS の乱数源が読めない時
    pub fn generate() -> Result<Self> {
        let mut seed = Zeroizing::new([0u8; 32]);
        alice_crypto::random::fill(seed.as_mut())
            .map_err(|e| anyhow::anyhow!("OS random source: {e:?}"))?;
        Ok(Self::from_bytes(&seed))
    }

    /// 秘密鍵バイトから復元
    pub fn from_bytes(bytes: &[u8; 32]) -> Self {
        Self {
            seed: Zeroizing::new(*bytes),
            keys: KeyPair::from_seed(bytes),
        }
    }

    /// 秘密鍵バイト (受け取った側が drop した時に消える)
    pub fn secret_bytes(&self) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(*self.seed)
    }

    /// 公開鍵バイト（バイナリに埋め込み用）
    pub fn public_key_bytes(&self) -> [u8; PUBLIC_KEY_LENGTH] {
        *self.keys.public().as_bytes()
    }

    /// ライセンスキーを発行
    pub fn issue(&self, tier: Tier, user_id: &str, valid_days: i64) -> Result<LicenseKey> {
        let issued_at = crate::clock::now();
        // a span past the representable range (`i64::MAX` days, or just 100 million days) is an
        // error, not an expiry held at the end of time
        let expires_at = issued_at
            .checked_plus_days(valid_days)
            .with_context(|| {
                format!("valid_days = {valid_days} is outside the representable range (about +-96 million days)")
            })?;
        let payload = LicensePayload {
            tier,
            user_id: user_id.to_string(),
            issued_at,
            expires_at,
        };

        let payload_bytes = serde_json::to_vec(&payload)?;
        let signature = self.keys.sign(&payload_bytes);

        Ok(LicenseKey {
            payload,
            signature: signature.0.to_vec(),
            signed_payload: payload_bytes,
        })
    }
}

/// ライセンス検証器（アプリ側で使用）
pub struct LicenseVerifier {
    public_key: alice_sign::PublicKey,
}

impl LicenseVerifier {
    pub fn new(public_key_bytes: &[u8; PUBLIC_KEY_LENGTH]) -> Result<Self> {
        // refuse bytes that are not a key here rather than at every verify: alice-sign reads only
        // the canonical encoding of a curve point that is not of small order
        let public_key = alice_sign::PublicKey::from_bytes(public_key_bytes)
            .map_err(|e| anyhow::anyhow!("invalid license public key: {e}"))?;
        Ok(Self { public_key })
    }

    /// DID の公開鍵からライセンス検証器を作成
    pub fn from_did_public_key(public_key: &[u8]) -> Result<Self> {
        if public_key.len() != PUBLIC_KEY_LENGTH {
            bail!("invalid public key length: {}", public_key.len());
        }
        let bytes: [u8; PUBLIC_KEY_LENGTH] = public_key
            .try_into()
            .expect("length guarded by preceding check");
        Self::new(&bytes)
    }

    /// [`Self::verify_at`] with the system clock
    pub fn verify(&self, key: &LicenseKey) -> Result<LicensePayload> {
        self.verify_at(key, crate::clock::now())
    }

    /// The payload read from the signed bytes, if the signature is a strict Ed25519
    /// signature (alice-sign `verify_strict`) of the payload bytes exactly as issued
    /// or received, and `now` is not after its `expires_at` (`key.payload` is not
    /// trusted: a changed field there is not what was signed)
    pub fn verify_at(&self, key: &LicenseKey, now: Timestamp) -> Result<LicensePayload> {
        let sig_bytes: [u8; SIGNATURE_LENGTH] = key
            .signature
            .as_slice()
            .try_into()
            .map_err(|_| anyhow::anyhow!("invalid signature length"))?;
        if !self
            .public_key
            .verify_strict(&key.signed_payload, &alice_sign::Signature(sig_bytes))
        {
            bail!("license signature does not verify");
        }
        let payload: LicensePayload = serde_json::from_slice(&key.signed_payload)?;
        if now > payload.expires_at {
            bail!("license expired");
        }
        Ok(payload)
    }
}

impl LicenseKey {
    /// The base64 of `{"payload": <the signed payload bytes>, "signature": [...]}`
    pub fn to_base64(&self) -> Result<String> {
        use base64::Engine;
        let payload = std::str::from_utf8(&self.signed_payload)
            .ok()
            .and_then(|s| serde_json::value::RawValue::from_string(s.to_owned()).ok())
            .context("the key has no signed payload bytes")?;
        let bytes = serde_json::to_vec(&LicenseKeyWire {
            payload: &payload,
            signature: self.signature.clone(),
        })?;
        Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    /// Decode a key, keeping the payload bytes it carries for [`LicenseVerifier::verify_at`]
    pub fn from_base64(encoded: &str) -> Result<Self> {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(encoded.trim())?;
        let wire: LicenseKeyWire<'_> = serde_json::from_slice(&bytes)?;
        let payload: LicensePayload = serde_json::from_str(wire.payload.get())?;
        Ok(Self {
            payload,
            signature: wire.signature,
            signed_payload: wire.payload.get().as_bytes().to_vec(),
        })
    }
}

/// The tier a stored key (base64, as saved with the profile) gives at `now`: the
/// payload's tier if the key verifies and has not expired, otherwise Free
#[must_use]
pub fn tier_of_stored_key(stored: &str, verifier: &LicenseVerifier, now: Timestamp) -> Tier {
    if stored.trim().is_empty() {
        return Tier::Free;
    }
    LicenseKey::from_base64(stored)
        .ok()
        .and_then(|key| verifier.verify_at(&key, now).ok().map(|p| p.tier))
        .unwrap_or(Tier::Free)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_and_verify_roundtrip() {
        let issuer = LicenseIssuer::generate().unwrap();
        let key = issuer.issue(Tier::Pro, "user-42", 30).unwrap();

        let verifier = LicenseVerifier::new(&issuer.public_key_bytes()).unwrap();
        let payload = verifier.verify(&key).unwrap();

        assert_eq!(payload.tier, Tier::Pro);
        assert_eq!(payload.user_id, "user-42");
    }

    #[test]
    fn base64_roundtrip() {
        let issuer = LicenseIssuer::generate().unwrap();
        let key = issuer.issue(Tier::General, "user-1", 365).unwrap();

        let encoded = key.to_base64().unwrap();
        let decoded = LicenseKey::from_base64(&encoded).unwrap();

        let verifier = LicenseVerifier::new(&issuer.public_key_bytes()).unwrap();
        let payload = verifier.verify(&decoded).unwrap();
        assert_eq!(payload.tier, Tier::General);
    }

    #[test]
    fn wrong_public_key_rejects() {
        let issuer = LicenseIssuer::generate().unwrap();
        let key = issuer.issue(Tier::Pro, "user", 30).unwrap();

        let other_issuer = LicenseIssuer::generate().unwrap();
        let verifier = LicenseVerifier::new(&other_issuer.public_key_bytes()).unwrap();
        assert!(verifier.verify(&key).is_err());
    }

    #[test]
    fn tampered_payload_rejects() {
        let issuer = LicenseIssuer::generate().unwrap();
        let verifier = LicenseVerifier::new(&issuer.public_key_bytes()).unwrap();
        // a field changed in memory is not what was signed: the signed tier is returned
        let mut key = issuer.issue(Tier::Free, "user", 30).unwrap();
        key.payload.tier = Tier::Enterprise;
        assert_eq!(verifier.verify(&key).unwrap().tier, Tier::Free);
        // a field changed in the encoded key is refused
        use base64::Engine;
        let json = String::from_utf8(
            base64::engine::general_purpose::STANDARD
                .decode(
                    issuer
                        .issue(Tier::Free, "user", 30)
                        .unwrap()
                        .to_base64()
                        .unwrap(),
                )
                .unwrap(),
        )
        .unwrap();
        assert!(json.contains("\"tier\":\"Free\""));
        let forged = base64::engine::general_purpose::STANDARD
            .encode(json.replace("\"tier\":\"Free\"", "\"tier\":\"Enterprise\""));
        assert!(
            verifier
                .verify(&LicenseKey::from_base64(&forged).unwrap())
                .is_err()
        );
    }

    #[test]
    fn expired_license_rejects() {
        let issuer = LicenseIssuer::generate().unwrap();
        let key = issuer.issue(Tier::Pro, "user", -1).unwrap();

        let verifier = LicenseVerifier::new(&issuer.public_key_bytes()).unwrap();
        assert!(verifier.verify(&key).is_err());
    }

    #[test]
    fn invalid_signature_length_rejected() {
        let key = LicenseKey {
            payload: LicensePayload {
                tier: Tier::Pro,
                user_id: "test".to_string(),
                issued_at: crate::clock::now(),
                expires_at: crate::clock::now().plus_days(30),
            },
            signature: vec![0u8; 10],
            signed_payload: Vec::new(),
        };
        let issuer = LicenseIssuer::generate().unwrap();
        let verifier = LicenseVerifier::new(&issuer.public_key_bytes()).unwrap();
        assert!(verifier.verify(&key).is_err());
    }

    /// oracle: RFC 8032 / the curve's own encodings, not this module's output: the identity point
    /// (y = 1, small order), the identity written as y = p + 1 (not canonical), y = p + 3 (on the curve,
    /// not canonical, canonical form y = 3) and y = 2 (no x on the curve) are not license keys
    #[test]
    fn a_verifier_refuses_bytes_that_are_not_a_canonical_key_of_large_order() {
        let mut identity = [0u8; 32];
        identity[0] = 1;
        let mut identity_p1 = [0xffu8; 32];
        identity_p1[0] = 0xee;
        identity_p1[31] = 0x7f;
        let mut y_p3 = [0xffu8; 32];
        y_p3[0] = 0xf0;
        y_p3[31] = 0x7f;
        let mut off_curve = [0u8; 32];
        off_curve[0] = 2;
        for (bytes, what) in [
            (identity, "small order"),
            (identity_p1, "y = p + 1"),
            (y_p3, "y = p + 3"),
            (off_curve, "not on the curve"),
        ] {
            assert!(LicenseVerifier::new(&bytes).is_err(), "{what}");
            assert!(
                LicenseVerifier::from_did_public_key(&bytes).is_err(),
                "{what}"
            );
        }
        // the canonical form of y = p + 3 is a key, and an issuer's key is one
        let mut y3 = [0u8; 32];
        y3[0] = 3;
        assert!(LicenseVerifier::new(&y3).is_ok());
        assert!(
            LicenseVerifier::new(&LicenseIssuer::generate().unwrap().public_key_bytes()).is_ok()
        );
    }

    #[test]
    fn from_base64_invalid_input() {
        assert!(LicenseKey::from_base64("not-valid-base64!!!").is_err());
    }

    #[test]
    fn all_tiers_can_be_issued() {
        let issuer = LicenseIssuer::generate().unwrap();
        let verifier = LicenseVerifier::new(&issuer.public_key_bytes()).unwrap();

        for tier in [Tier::Free, Tier::General, Tier::Pro, Tier::Enterprise] {
            let key = issuer.issue(tier, "user", 30).unwrap();
            let payload = verifier.verify(&key).unwrap();
            assert_eq!(payload.tier, tier);
        }
    }

    #[test]
    fn issuer_from_bytes_roundtrip() {
        let issuer = LicenseIssuer::generate().unwrap();
        let secret = issuer.secret_bytes();
        let restored = LicenseIssuer::from_bytes(&secret);
        assert_eq!(issuer.public_key_bytes(), restored.public_key_bytes());
    }
}
