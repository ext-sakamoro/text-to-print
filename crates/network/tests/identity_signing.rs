//! The identity's Ed25519 signing, through `Identity::load_or_create` and `Identity::sign`
//!
//! * oracle: RFC 8032 section 7.1 TEST 1 (secret, public key and the signature of the empty message)
//! * oracle: bytes recorded from the previous implementation (ed25519-dalek 2): an `identity.key`
//!   of 32 bytes 0x24 gave this DID and this signature, and must still give them, so identities
//!   already on disk keep their DID and their signatures
//! * a new identity takes its seed from the OS random source: two new identities differ and the
//!   seed written to disk is not all zero

use text_to_print_network::identity::Identity;

fn hex32(s: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    hex::decode_to_slice(s, &mut out).unwrap();
    out
}

fn load(seed: &[u8]) -> (tempfile::TempDir, Identity) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("identity.key"), seed).unwrap();
    let id = Identity::load_or_create(dir.path()).unwrap();
    (dir, id)
}

#[test]
fn rfc8032_test_1() {
    let secret = hex32("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    let (_dir, id) = load(&secret[..]);
    assert_eq!(
        id.did.id,
        "did:key:d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    );
    assert_eq!(
        hex::encode(id.sign(b"")),
        "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
    );
}

#[test]
fn an_identity_written_by_the_previous_implementation_keeps_its_did_and_signatures() {
    let (_dir, id) = load(&[0x24u8; 32][..]);
    assert_eq!(
        id.did.id,
        "did:key:58936604abda112bc94933569c82f8d0cc0ddf92a3f8329f2f448f7f484a594c"
    );
    assert_eq!(
        hex::encode(id.sign(b"text-to-print identity backcompat")),
        "c8b9878dc7ad0d0484d1dcdb01cf3fb2e168569da16698d907e4227244adc227ed1e984b18bc84d7b5438b9e913f279bb8c163c599335d25075f5a86235a5007"
    );
}

#[test]
fn a_new_identity_has_a_random_seed_on_disk() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let ia = Identity::load_or_create(a.path()).unwrap();
    let ib = Identity::load_or_create(b.path()).unwrap();
    assert_ne!(ia.did.id, ib.did.id);
    let seed = std::fs::read(a.path().join("identity.key")).unwrap();
    assert_eq!(seed.len(), 32);
    assert_ne!(seed, vec![0u8; 32]);
    // the seed on disk is the identity's: loading it again gives the same DID
    assert_eq!(
        Identity::load_or_create(a.path()).unwrap().did.id,
        ia.did.id
    );
}

#[test]
fn a_short_key_file_is_an_error_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("identity.key"), [1u8; 31]).unwrap();
    assert!(Identity::load_or_create(dir.path()).is_err());
}
