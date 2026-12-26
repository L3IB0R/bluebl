//! BlueBl: núcleo portable del chat mesh (protocolo, identidad, malla).

pub mod app;
pub mod commands;
pub mod config;
pub mod deps;
pub mod identity;
pub mod mesh;
pub mod net;
#[cfg(unix)]
pub mod nodo;
pub mod pairing;
pub mod private_chat;
pub mod proto;
pub mod themes;
pub mod ui;
