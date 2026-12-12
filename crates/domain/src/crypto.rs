//! Cryptographic hashing and Ed25519 verification backed by `sha2` and `ed25519-dalek`.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

#[must_use]
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&sha256_bytes(data))
}

#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    let t = text.trim();
    if !t.len().is_multiple_of(2) {
        return Err("tamanho hex ímpar".into());
    }
    let mut out = Vec::with_capacity(t.len() / 2);
    for chunk in t.as_bytes().as_chunks::<2>().0 {
        let hi = hex_nibble(chunk[0]).ok_or_else(|| "caractere hex inválido".to_string())?;
        let lo = hex_nibble(chunk[1]).ok_or_else(|| "caractere hex inválido".to_string())?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn verify_ed25519(
    public_key_hex: &str,
    message: &[u8],
    signature_hex: &str,
) -> Result<bool, String> {
    let pk_bytes =
        hex_decode(public_key_hex).map_err(|e| format!("chave pública inválida: {e}"))?;
    let pk_arr: [u8; 32] = pk_bytes
        .try_into()
        .map_err(|_| "chave pública deve ter 32 bytes".to_string())?;
    let verifying_key =
        VerifyingKey::from_bytes(&pk_arr).map_err(|e| format!("chave pública inválida: {e}"))?;

    let sig_bytes = hex_decode(signature_hex).map_err(|e| format!("assinatura inválida: {e}"))?;
    let sig_arr: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "assinatura deve ter 64 bytes".to_string())?;
    let signature = Signature::from_bytes(&sig_arr);

    Ok(verifying_key.verify(message, &signature).is_ok())
}

pub fn sign_ed25519(seed_hex: &str, message: &[u8]) -> Result<(String, String), String> {
    let seed_bytes = hex_decode(seed_hex).map_err(|e| format!("chave privada inválida: {e}"))?;
    let seed_arr: [u8; 32] = seed_bytes
        .try_into()
        .map_err(|_| "chave privada deve ter 32 bytes".to_string())?;
    let signing_key = SigningKey::from_bytes(&seed_arr);
    let pub_hex = hex_encode(signing_key.verifying_key().as_bytes());
    let sig = signing_key.sign(message);
    Ok((pub_hex, hex_encode(&sig.to_bytes())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_sha256_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn rfc8032_vector_1() {
        let sk = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
        let pk = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
        let expected_sig = "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
            5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b";
        let (derived_pk, sig) = sign_ed25519(sk, b"").unwrap();
        assert_eq!(derived_pk, pk);
        assert_eq!(sig, expected_sig);
        assert!(verify_ed25519(pk, b"", expected_sig).unwrap());
        assert!(!verify_ed25519(pk, b"x", expected_sig).unwrap());
    }
}
