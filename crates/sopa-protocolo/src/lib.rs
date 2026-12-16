//! # sopa-protocolo
//!
//! Contrato entre o servidor e o frontend.
//!
//! - [`mensagens`]: comandos e metadados em JSON (texto no WebSocket).
//!   Os tipos TypeScript em `web/src/tipos/` são gerados daqui com `ts-rs`
//!   (`cargo test -p sopa-protocolo`); nunca edite aqueles arquivos à mão.
//! - [`frame`]: estado das partículas em frames binários compactos.

pub mod frame;
pub mod mensagens;
pub mod quimica;
