//! Vinculacion por codigo corto.
//!
//! La clave se deriva del codigo usando como sal la huella del certificado TLS que cada
//! extremo ve. Un intermediario presenta otro certificado, asi que sus pruebas no valen.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

/// Sin 0/O ni 1/I/L para que no se confundan al teclearlos.
pub const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
pub const CODE_LENGTH: usize = 8;
const ROUNDS: u32 = 200_000;

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

pub fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    // Sin azar del sistema no hay seguridad posible: mejor detenerse.
    getrandom::getrandom(&mut bytes).expect("el sistema no entrega numeros aleatorios");
    bytes
}

pub fn random_code() -> String {
    // Se descartan los bytes que romperian la distribucion uniforme.
    let limit = 256 - 256 % CODE_ALPHABET.len();
    let mut code = String::with_capacity(CODE_LENGTH);
    while code.len() < CODE_LENGTH {
        let byte = random::<1>()[0] as usize;
        if byte < limit {
            code.push(CODE_ALPHABET[byte % CODE_ALPHABET.len()] as char);
        }
    }
    code
}

/// Quita espacios y guiones que escriba el usuario.
pub fn normalize_code(text: &str) -> String {
    text.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect()
}

pub fn pairing_key(code: &str, fingerprint: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(code.as_bytes(), fingerprint, ROUNDS, &mut key);
    key
}

fn mac(key: &[u8; 32], role: &str, server_nonce: &str, client_nonce: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC admite cualquier longitud");
    mac.update(format!("{role}|{server_nonce}|{client_nonce}").as_bytes());
    mac
}

pub fn proof(key: &[u8; 32], role: &str, server_nonce: &str, client_nonce: &str) -> String {
    hex(&mac(key, role, server_nonce, client_nonce).finalize().into_bytes())
}

/// Comparacion en tiempo constante.
pub fn verify(key: &[u8; 32], role: &str, server_nonce: &str, client_nonce: &str, given: &str) -> bool {
    unhex(given).is_some_and(|bytes| mac(key, role, server_nonce, client_nonce).verify_slice(&bytes).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_use_the_alphabet() {
        let code = random_code();
        assert_eq!(code.len(), CODE_LENGTH);
        assert!(code.bytes().all(|b| CODE_ALPHABET.contains(&b)));
        assert_eq!(normalize_code(" abcd-efgh "), "ABCDEFGH");
    }

    #[test]
    fn proof_depends_on_certificate_and_role() {
        let a = pairing_key("ABCDEFGH", &[1; 32]);
        let b = pairing_key("ABCDEFGH", &[2; 32]);
        let p = proof(&a, "client", "s", "c");
        assert!(verify(&a, "client", "s", "c", &p));
        assert!(!verify(&b, "client", "s", "c", &p));
        assert!(!verify(&a, "server", "s", "c", &p));
        assert!(!verify(&a, "client", "s", "c", "zz"));
        assert!(!verify(&a, "client", "s", "c", "ñ"));
    }
}
