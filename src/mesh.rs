//! Backend de malla: transporta paquetes entre la TUI y la radio.
//!
//! Fase 0: sin radio — el canal existe para que la interfaz funcione
//! completa; la Fase 1 conecta aquí el backend BLE (BlueZ).

use std::sync::mpsc::{channel, Receiver, Sender};

/// Lo que la malla le cuenta a la interfaz.
#[derive(Clone, Debug)]
pub enum MeshEvent {
    PeerJoined {
        id: String,
        nickname: String,
        /// Claves públicas del announce (hex): con ellas la TUI comprueba
        /// que un contacto conocido no cambió de identidad.
        noise_public: String,
        signing_public: String,
        /// El anuncio declara la capacidad de privados cifrados.
        can_private: bool,
    },
    PeerLeft {
        id: String,
    },
    /// Cambió el enlace directo (solo éste permite privados: sin relevo).
    DirectLink {
        id: String,
        direct: bool,
    },
    Message {
        /// ID completo del remitente (16 hex); la TUI lo resuelve a apodo.
        from: String,
        /// Apodo que el remitente declara en su payload, si lo trae.
        nick: Option<String>,
        /// Canal declarado en el payload (binario). La interfaz sólo
        /// acepta `None` (texto plano) o `#general`: el resto se descarta.
        channel: Option<String>,
        text: String,
        /// Apodos mencionados con `@apodo` en el payload binario.
        mentions: Vec<String>,
    },
    /// Privado entrante ya verificado (firma + identidad) y descifrado.
    PrivateMessage {
        from: String,
        nick: Option<String>,
        text: String,
    },
    /// No se pudo entregar un privado: no hay enlace directo con ese peer.
    PrivateFailed {
        id: String,
    },
    Status(String),
}

/// Emisor que usa el backend para hablar con la TUI.
pub type MeshTx = Sender<MeshEvent>;

/// Crea el canal de malla. Sin radio todavía: el canal queda abierto y
/// quieto hasta que entre el backend BLE.
pub fn offline() -> (MeshTx, Receiver<MeshEvent>) {
    channel()
}
