//! Licence keys across the change of Ed25519 implementation
//!
//! * oracle: a licence key issued by the previous implementation (ed25519-dalek 2) from the secret
//!   of 32 bytes 0x42, recorded as its base64 wire form, with that secret's public key: the key
//!   still decodes and verifies, and the same secret still gives the same public key
//! * oracle: RFC 8032 section 7.1 TEST 1, the public key of its secret
//! * a generated issuer takes its secret from the OS random source: two issuers differ and the
//!   secret is not all zero, and a licence it issues verifies under its own public key only

use text_to_print_core::license::{LicenseIssuer, LicenseKey, LicenseVerifier};
use text_to_print_core::tier::Tier;

const RECORDED_PUBLIC: &str = "2152f8d19b791d24453242e15f2eab6cb7cffa7b6a5ed30097960e069881db12";
const RECORDED_KEY: &str = "eyJwYXlsb2FkIjp7InRpZXIiOiJQcm8iLCJ1c2VyX2lkIjoidXNlci1iYWNrY29tcGF0IiwiaXNzdWVkX2F0IjoiMjAyNi0xMS0zMFQwODozMzozNS44MjY1MTBaIiwiZXhwaXJlc19hdCI6IjIxMjYtMTEtMDZUMDg6MzM6MzUuODI2NTEwWiJ9LCJzaWduYXR1cmUiOlsyNTQsMTgxLDEzOSw5NiwyMzksMTc1LDEwNyw5Nyw4OCwxNjgsOSwxODEsNzQsMjUwLDIzMyw0NCwyMzMsMTQsODgsMTE0LDEzMSwyMDcsMjA0LDE3NywyMzAsMTIyLDIzNiwyMjUsMTM5LDEwNiwxNjIsMjM2LDI5LDk0LDc0LDE2NCwyNDMsMTI0LDIxOSwxMTksMTI0LDIzMywxLDEyMywxNzAsMSwxOTcsMjIzLDc2LDEwOCw5MywyMjUsMTU5LDUyLDExLDI0NywyNDYsNDIsMjE5LDE2NSwyMjgsMTUwLDIwOCwxXX0=";

fn hex32(s: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    hex::decode_to_slice(s, &mut out).unwrap();
    out
}

#[test]
fn a_key_issued_by_the_previous_implementation_still_verifies() {
    let public = hex32(RECORDED_PUBLIC);
    let key = LicenseKey::from_base64(RECORDED_KEY).unwrap();
    let payload = LicenseVerifier::new(&public).unwrap().verify(&key).unwrap();
    assert_eq!(payload.tier, Tier::Pro);
    assert_eq!(payload.user_id, "user-backcompat");
    // one flipped signature byte no longer verifies
    let mut bad = LicenseKey::from_base64(RECORDED_KEY).unwrap();
    bad.signature[0] ^= 1;
    assert!(LicenseVerifier::new(&public).unwrap().verify(&bad).is_err());
}

#[test]
fn the_same_secret_gives_the_same_public_key() {
    assert_eq!(
        hex::encode(LicenseIssuer::from_bytes(&[0x42u8; 32]).public_key_bytes()),
        RECORDED_PUBLIC
    );
    let rfc = hex32("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    assert_eq!(
        hex::encode(LicenseIssuer::from_bytes(&rfc).public_key_bytes()),
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    );
}

#[test]
fn a_key_issued_now_from_the_recorded_secret_verifies_under_the_recorded_public_key() {
    let key = LicenseIssuer::from_bytes(&[0x42u8; 32])
        .issue(Tier::General, "user-now", 30)
        .unwrap();
    let wire = LicenseKey::from_base64(&key.to_base64().unwrap()).unwrap();
    let payload = LicenseVerifier::new(&hex32(RECORDED_PUBLIC))
        .unwrap()
        .verify(&wire)
        .unwrap();
    assert_eq!(payload.user_id, "user-now");
}

#[test]
fn generated_issuers_have_random_secrets() {
    let a = LicenseIssuer::generate().expect("OS random source");
    let b = LicenseIssuer::generate().expect("OS random source");
    assert_ne!(*a.secret_bytes(), *b.secret_bytes());
    assert_ne!(*a.secret_bytes(), [0u8; 32]);
    let key = a.issue(Tier::Pro, "u", 1).unwrap();
    let wire = LicenseKey::from_base64(&key.to_base64().unwrap()).unwrap();
    assert!(
        LicenseVerifier::new(&a.public_key_bytes())
            .unwrap()
            .verify(&wire)
            .is_ok()
    );
    assert!(
        LicenseVerifier::new(&b.public_key_bytes())
            .unwrap()
            .verify(&wire)
            .is_err()
    );
}
