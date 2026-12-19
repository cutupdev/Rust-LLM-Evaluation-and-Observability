use rand::{distributions::Alphanumeric, Rng};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct ApiKeyMaterial {
    pub prefix: String,
    pub secret: String,
    pub hash: String,
}

pub fn generate_api_key() -> ApiKeyMaterial {
    let raw: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(40)
        .map(char::from)
        .collect();
    let secret = format!("leo_{raw}");
    let prefix = secret.chars().take(12).collect();
    let hash = hash_api_key(&secret);
    ApiKeyMaterial {
        prefix,
        secret,
        hash,
    }
}

pub fn hash_api_key(secret: &str) -> String {
    let digest = Sha256::digest(secret.as_bytes());
    hex::encode(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_key_hash_is_stable() {
        let material = generate_api_key();
        assert!(material.secret.starts_with("leo_"));
        assert_eq!(hash_api_key(&material.secret), material.hash);
        assert_ne!(hash_api_key("other"), material.hash);
    }
}
