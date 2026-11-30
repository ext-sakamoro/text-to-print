use alice_sign::KeyPair;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::Path;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Did {
    pub id: String,
    pub public_key: Vec<u8>,
}

pub struct Identity {
    /// RFC 8032 secret seed (the bytes of `identity.key`), wiped when the identity is dropped
    seed: Zeroizing<[u8; 32]>,
    keys: KeyPair,
    pub did: Did,
}

impl Identity {
    pub fn load_or_create(data_dir: &Path) -> Result<Self> {
        let key_path = data_dir.join("identity.key");

        let mut seed = Zeroizing::new([0u8; 32]);
        if key_path.exists() {
            let bytes = Zeroizing::new(std::fs::read(&key_path)?);
            let Some(head) = bytes.get(..32) else {
                anyhow::bail!(
                    "identity key file is {} bytes, expected at least 32",
                    bytes.len()
                );
            };
            seed.copy_from_slice(head);
        } else {
            // the OS CSPRNG through alice-crypto
            alice_crypto::random::fill(seed.as_mut())
                .map_err(|e| anyhow::anyhow!("OS random source: {e:?}"))?;
            std::fs::create_dir_all(data_dir)?;
            std::fs::write(&key_path, seed.as_ref())?;
        }

        let keys = KeyPair::from_seed(*seed);
        let public = keys.public();
        let did = Did {
            id: format!("did:key:{}", hex::encode(public.0)),
            public_key: public.0.to_vec(),
        };

        Ok(Self { seed, keys, did })
    }

    pub fn sign(&self, data: &[u8]) -> Vec<u8> {
        self.keys.sign(data).0.to_vec()
    }

    /// A copy of the signing seed for [`crate::gallery_client`] to sign
    /// publish / delete canonical messages with; the copy is wiped when the
    /// caller drops it Callers must not persist or log it
    #[must_use]
    pub fn signing_seed(&self) -> Zeroizing<[u8; 32]> {
        Zeroizing::new(*self.seed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alice_sign::{PublicKey, Signature};

    fn public_key(id: &Identity) -> PublicKey {
        PublicKey(id.did.public_key.as_slice().try_into().unwrap())
    }

    #[test]
    fn create_new_identity() {
        let dir = tempfile::tempdir().unwrap();
        let id = Identity::load_or_create(dir.path()).unwrap();
        assert!(id.did.id.starts_with("did:key:"));
        assert_eq!(id.did.public_key.len(), 32);
    }

    #[test]
    fn identity_persists_across_loads() {
        let dir = tempfile::tempdir().unwrap();
        let id1 = Identity::load_or_create(dir.path()).unwrap();
        let id2 = Identity::load_or_create(dir.path()).unwrap();
        assert_eq!(id1.did.id, id2.did.id);
        assert_eq!(id1.did.public_key, id2.did.public_key);
    }

    #[test]
    fn sign_and_verify() {
        let dir = tempfile::tempdir().unwrap();
        let id = Identity::load_or_create(dir.path()).unwrap();
        let data = b"hello ALICE";
        let sig_bytes = id.sign(data);
        let sig = Signature(sig_bytes[..64].try_into().unwrap());
        assert!(public_key(&id).verify_strict(data, &sig));
    }

    #[test]
    fn sign_rejects_tampered_data() {
        let dir = tempfile::tempdir().unwrap();
        let id = Identity::load_or_create(dir.path()).unwrap();
        let sig_bytes = id.sign(b"original");
        let sig = Signature(sig_bytes[..64].try_into().unwrap());
        assert!(!public_key(&id).verify(b"tampered", &sig));
    }

    #[test]
    fn did_format() {
        let dir = tempfile::tempdir().unwrap();
        let id = Identity::load_or_create(dir.path()).unwrap();
        // did:key: + 64 hex chars (32 bytes)
        assert_eq!(id.did.id.len(), "did:key:".len() + 64);
    }
}
