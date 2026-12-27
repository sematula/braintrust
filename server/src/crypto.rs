use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use loco_rs::environment::Environment;
use rand::RngCore;
use sha2::{Digest, Sha256};

const DEV_FALLBACK_KEY: &str = "braintrust-dev-only-master-key-do-not-use-in-prod";

#[derive(Clone)]
pub struct CredentialCipher {
    key: [u8; 32],
    pub used_dev_fallback: bool,
}

impl CredentialCipher {
    pub fn from_env(environment: &Environment) -> loco_rs::Result<Self> {
        match std::env::var("BRAINTRUST_MASTER_KEY") {
            Ok(value) if !value.trim().is_empty() => Ok(Self::from_secret(value.trim(), false)),
            _ => {
                if matches!(environment, Environment::Production) {
                    return Err(loco_rs::Error::Message(
                        "BRAINTRUST_MASTER_KEY must be set in production".into(),
                    ));
                }
                tracing::warn!(
                    "BRAINTRUST_MASTER_KEY is unset; using a development fallback key. Set BRAINTRUST_MASTER_KEY before storing real credentials."
                );
                Ok(Self::from_secret(DEV_FALLBACK_KEY, true))
            }
        }
    }

    pub fn from_secret(secret: &str, used_dev_fallback: bool) -> Self {
        let digest = Sha256::digest(secret.as_bytes());
        let mut key = [0u8; 32];
        key.copy_from_slice(&digest);
        Self {
            key,
            used_dev_fallback,
        }
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<String, String> {
        let cipher = Aes256Gcm::new_from_slice(&self.key).map_err(|e| e.to_string())?;
        let mut nonce_bytes = [0u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| e.to_string())?;
        let mut packed = nonce_bytes.to_vec();
        packed.extend(ciphertext);
        Ok(base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            packed,
        ))
    }

    pub fn decrypt(&self, packed_b64: &str) -> Result<String, String> {
        let packed = base64::Engine::decode(
            &base64::engine::general_purpose::STANDARD,
            packed_b64,
        )
        .map_err(|e| e.to_string())?;
        if packed.len() < 13 {
            return Err("ciphertext too short".into());
        }
        let (nonce_bytes, ciphertext) = packed.split_at(12);
        let cipher = Aes256Gcm::new_from_slice(&self.key).map_err(|e| e.to_string())?;
        let nonce = Nonce::from_slice(nonce_bytes);
        let plaintext = cipher
            .decrypt(nonce, ciphertext)
            .map_err(|_| "failed to decrypt credential".to_string())?;
        String::from_utf8(plaintext).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_and_decrypts_round_trip() {
        let cipher = CredentialCipher::from_secret("unit-test-master-key", false);
        let packed = cipher.encrypt("sk-live-secret").unwrap();
        assert_ne!(packed, "sk-live-secret");
        assert_eq!(cipher.decrypt(&packed).unwrap(), "sk-live-secret");
    }

    #[test]
    fn different_keys_cannot_decrypt() {
        let a = CredentialCipher::from_secret("key-a", false);
        let b = CredentialCipher::from_secret("key-b", false);
        let packed = a.encrypt("token").unwrap();
        assert!(b.decrypt(&packed).is_err());
    }
}
