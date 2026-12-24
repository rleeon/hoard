use anyhow::Result;
use argon2::{
    password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier},
    Argon2, Params,
};
use rand::Rng;
use sha2::{Digest, Sha256};

pub fn hash_password(plain: &str) -> Result<String> {
    // Memory: 19 MiB, iterations: 2, parallelism: 1
    let params = Params::new(19 * 1024, 2, 1, None)
        .map_err(|e| anyhow::anyhow!("argon2 params error: {e}"))?;
    let argon2 = Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let hash = argon2
        .hash_password(plain.as_bytes())
        .map_err(|e| anyhow::anyhow!("password hashing failed: {e}"))?;
    Ok(hash.to_string())
}

pub fn verify_password(plain: &str, hash: &str) -> Result<bool> {
    let parsed =
        PasswordHash::new(hash).map_err(|e| anyhow::anyhow!("invalid password hash: {e}"))?;
    Ok(Argon2::default()
        .verify_password(plain.as_bytes(), &parsed)
        .is_ok())
}

pub fn generate_token() -> String {
    let bytes: [u8; 32] = rand::thread_rng().gen();
    format!("hoard_v1_{}", hex::encode(bytes))
}

pub fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn password_roundtrip() {
        let hash = hash_password("hunter2").unwrap();
        assert!(verify_password("hunter2", &hash).unwrap());
        assert!(!verify_password("wrong", &hash).unwrap());
    }

    // Written by argon2 0.5. Every password in a deployed database looks like
    // this, so a bump that stops reading it locks everyone out.
    #[test]
    fn stored_hash_still_verifies() {
        let stored = "$argon2id$v=19$m=19456,t=2,p=1$dwdr1Uu08DD/YdPshYm8Hw$CsyBFxhO3FYp0ZfsTiMAxNYlFxffO5FLGRG1FqDg+BA";
        assert!(verify_password("hunter2", stored).unwrap());
        assert!(!verify_password("wrong", stored).unwrap());
    }

    // Databases also move back: a server rolled back to an older build has to
    // read what this one wrote, so the shape of the string is part of the deal.
    #[test]
    fn hash_format_is_stable() {
        let hash = hash_password("hunter2").unwrap();
        let fields: Vec<&str> = hash.split('$').collect();
        assert_eq!(fields[1..4], ["argon2id", "v=19", "m=19456,t=2,p=1"]);
        assert_eq!((fields[4].len(), fields[5].len()), (22, 43));
        assert_ne!(hash, hash_password("hunter2").unwrap(), "salt must differ");
    }

    #[test]
    fn token_uniqueness() {
        let tokens: HashSet<String> = (0..1000).map(|_| generate_token()).collect();
        assert_eq!(tokens.len(), 1000);
    }

    #[test]
    fn token_format() {
        let t = generate_token();
        assert!(t.starts_with("hoard_v1_"));
        assert_eq!(t.len(), 9 + 64); // prefix + 64 hex chars
    }
}
