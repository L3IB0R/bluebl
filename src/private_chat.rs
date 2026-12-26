//! Mensajes privados cifrados de BlueBl (sobre v1).
//!
//! - Clave: X25519 entre las claves Noise de identidad + HKDF-SHA256.
//! - Cifra: ChaCha20-Poly1305 con nonce aleatorio de 12 bytes.
//! - AAD: versión + emisor + destinatario + timestamp del paquete.
//! - Sobre: `version(1) || nonce(12) || ciphertext || tag(16)`.
//! - El paquete exterior va firmado con Ed25519 y dirigido al peer ID
//!   del destinatario (solo alcance directo, sin relevo).
//!
//! Es el mismo formato que `PrivateChat.kt` en Android: hay un fixture
//! cruzado en ambos repos para detectar cualquier divergencia.

use crate::identity::Identity;
use crate::proto::ChatMessage;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use x25519_dalek::PublicKey;

/// Capacidad anunciada en el TLV de capabilities: entiende privados cifrados.
pub const CAP_PRIVATE: u64 = 0x01;
pub const VERSION: u8 = 1;
const SALT: &[u8] = b"bluebl-dm-v1";
const INFO_PREFIX: &[u8] = b"bluebl-dm-v1";

fn derive_key(shared: &[u8; 32], sender: &[u8; 8], recipient: &[u8; 8]) -> [u8; 32] {
    let mut info = Vec::with_capacity(INFO_PREFIX.len() + 16);
    info.extend_from_slice(INFO_PREFIX);
    info.extend_from_slice(sender);
    info.extend_from_slice(recipient);
    let hk = Hkdf::<Sha256>::new(Some(SALT), shared);
    let mut key = [0u8; 32];
    hk.expand(&info, &mut key).expect("32 bytes de clave");
    key
}

fn build_aad(sender: &[u8; 8], recipient: &[u8; 8], timestamp_ms: u64) -> Vec<u8> {
    let mut aad = Vec::with_capacity(INFO_PREFIX.len() + 16 + 8);
    aad.extend_from_slice(INFO_PREFIX);
    aad.extend_from_slice(sender);
    aad.extend_from_slice(recipient);
    aad.extend_from_slice(&timestamp_ms.to_be_bytes());
    aad
}

fn encrypt(
    key: &[u8; 32],
    nonce: &[u8; 12],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>, String> {
    let cipher = ChaCha20Poly1305::new(key.into());
    let ct = cipher
        .encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| "no se pudo cifrar el privado".to_string())?;
    let mut out = Vec::with_capacity(1 + 12 + ct.len());
    out.push(VERSION);
    out.extend_from_slice(nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

fn decrypt(key: &[u8; 32], envelope: &[u8], aad: &[u8]) -> Result<Vec<u8>, String> {
    if envelope.len() < 1 + 12 + 16 || envelope[0] != VERSION {
        return Err("sobre privado inválido".into());
    }
    let nonce = &envelope[1..13];
    let cipher = ChaCha20Poly1305::new(key.into());
    cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: &envelope[13..],
                aad,
            },
        )
        .map_err(|_| "no se pudo descifrar el privado".into())
}

/// Cifra un ChatMessage interior con la identidad local (X25519 + HKDF +
/// ChaCha20-Poly1305). `nonce` y `message_id` son parámetros para poder
/// fijar un fixture determinista en los tests.
#[allow(clippy::too_many_arguments)]
pub fn seal(
    identity: &Identity,
    peer_noise_public: &[u8; 32],
    recipient_id: &[u8; 8],
    sender_nick: &str,
    text: &str,
    timestamp_ms: u64,
    nonce: &[u8; 12],
    message_id: Option<String>,
    private_flag: bool,
) -> Result<Vec<u8>, String> {
    let mut msg = ChatMessage::new(sender_nick, text);
    msg.timestamp_ms = timestamp_ms;
    if let Some(id) = message_id {
        msg.id = id;
    }
    msg.is_private = private_flag;
    let plaintext = msg.encode();
    let their_pub = PublicKey::from(*peer_noise_public);
    let shared = identity.noise_static_secret().diffie_hellman(&their_pub);
    let sender_id = identity.peer_id();
    let key = derive_key(shared.as_bytes(), &sender_id, recipient_id);
    let aad = build_aad(&sender_id, recipient_id, timestamp_ms);
    encrypt(&key, nonce, &plaintext, &aad)
}

/// Descifra un sobre privado entrante y devuelve su ChatMessage interior.
pub fn open(
    identity: &Identity,
    peer_noise_public: &[u8; 32],
    sender_id: &[u8; 8],
    recipient_id: &[u8; 8],
    timestamp_ms: u64,
    envelope: &[u8],
) -> Result<ChatMessage, String> {
    let their_pub = PublicKey::from(*peer_noise_public);
    let shared = identity.noise_static_secret().diffie_hellman(&their_pub);
    let key = derive_key(shared.as_bytes(), sender_id, recipient_id);
    let aad = build_aad(sender_id, recipient_id, timestamp_ms);
    let plain = decrypt(&key, envelope, &aad)?;
    ChatMessage::decode(&plain).map_err(|_| "ChatMessage interior ilegible".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alice() -> Identity {
        Identity::from_bytes([0x11; 32], [0x11; 32])
    }
    fn bob() -> Identity {
        Identity::from_bytes([0x22; 32], [0x22; 32])
    }

    #[test]
    fn ida_y_vuelta_cifra_y_descifra() {
        let a = alice();
        let b = bob();
        let nonce = [0xAB; 12];
        let ts = 1_700_000_000_456u64;
        let env = seal(
            &a,
            &b.noise_public(),
            &b.peer_id(),
            "luna",
            "hola secreto",
            ts,
            &nonce,
            Some("deadbeefcafebabe".into()),
            true,
        )
        .unwrap();
        let msg = open(&b, &a.noise_public(), &a.peer_id(), &b.peer_id(), ts, &env).unwrap();
        assert_eq!(msg.sender, "luna");
        assert_eq!(msg.content, "hola secreto");
        assert!(msg.is_private);
    }

    #[test]
    fn manipular_el_sobre_o_el_aad_falla() {
        let a = alice();
        let b = bob();
        let nonce = [7u8; 12];
        let ts = 1_700_000_000_456u64;
        let env = seal(&a, &b.noise_public(), &b.peer_id(), "luna", "hola", ts, &nonce, None, true).unwrap();
        assert!(open(&b, &a.noise_public(), &a.peer_id(), &b.peer_id(), ts, &env).is_ok());
        assert!(open(&b, &a.noise_public(), &a.peer_id(), &b.peer_id(), ts + 1, &env).is_err());
        let mut bad = env.clone();
        *bad.last_mut().unwrap() ^= 0xFF;
        assert!(open(&b, &a.noise_public(), &a.peer_id(), &b.peer_id(), ts, &bad).is_err());
    }

    #[test]
    fn fixture_cruzado_con_android() {
        let a = alice();
        let b = bob();
        let nonce: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        let ts = 1_700_000_000_456u64;
        assert_eq!(hex::encode(a.peer_id()), "d19bf3f082782c87");
        assert_eq!(hex::encode(b.peer_id()), "65cf5c9b1de5d41f");
        let env = seal(
            &a,
            &b.noise_public(),
            &b.peer_id(),
            "luna",
            "hola secreto",
            ts,
            &nonce,
            Some("deadbeefcafebabe".into()),
            true,
        )
        .unwrap();
        // Mismo sobre que PrivateChatTest.kt (Android).
        assert_eq!(
            hex::encode(&env),
            "01000102030405060708090a0b72c248556f62602b300ab053efa7a33ea6ed9840648d7f1a5b7bdf68d6bfeb491126f1bc2796b3afa5e3611bb96239cfe976b27a2949e4323ff0e90cbb"
        );
        let msg = open(&b, &a.noise_public(), &a.peer_id(), &b.peer_id(), ts, &env).unwrap();
        assert_eq!(msg.sender, "luna");
        assert_eq!(msg.content, "hola secreto");
        assert!(msg.is_private);

        // Paquete dirigido completo (con firma) para el mismo fixture.
        use crate::proto::packet::msg_type;
        use crate::proto::Packet;
        let mut pkt = Packet::new(msg_type::MESSAGE, a.peer_id(), env.clone());
        pkt.timestamp = ts;
        pkt.ttl = 1;
        pkt.recipient = Some(b.peer_id());
        pkt.sign(a.signing_key()).unwrap();
        let wire = pkt.encode(true).unwrap();
        // Mismo paquete firmado que PrivateChatTest.kt (Android).
        assert_eq!(
            hex::encode(&wire),
            "0102010000018bcfe569c803004ad19bf3f082782c8765cf5c9b1de5d41f01000102030405060708090a0b72c248556f62602b300ab053efa7a33ea6ed9840648d7f1a5b7bdf68d6bfeb491126f1bc2796b3afa5e3611bb96239cfe976b27a2949e4323ff0e90cbb6440ee7556fc90f0856ec43ad0f8fe9b45017f42337f9a0e84632877d125e514c0600b72943e4237424a432344dbb68e10ed21ee72d34e976d5ea7657c28980358585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858585858"
        );
        let decoded = Packet::decode(&wire).unwrap();
        assert_eq!(decoded.recipient, Some(b.peer_id()));
        assert_eq!(decoded.ttl, 1);
        assert!(decoded.verify(&a.verifying_key()).unwrap());
    }
}
