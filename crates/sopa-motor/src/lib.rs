//! # sopa-motor
//!
//! Motor de simulação de vida artificial da Sopa Primordial, em 2D ou 3D.
//!
//! O motor não sabe que existe servidor, rede ou disco: recebe estado + regras +
//! eventos e produz o próximo estado. Isso permite rodar em modo headless
//! (experimentos em lote, testes) e garante o determinismo.
//!
//! ## Garantia de determinismo
//!
//! Mesma build + mesma plataforma + mesma semente + mesmas regras + mesmos eventos
//! = mesmo estado, bit a bit, com qualquer número de threads do rayon.
//! As regras que sustentam isso estão documentadas em [`passo`] e em `docs/`.
//!
//! ## Onde a dimensão aparece
//!
//! O mundo é 3D quando `profundidade > 0`. Com profundidade 0 ele é 2D e dá
//! exatamente os mesmos bits de antes do 3D existir (universos antigos
//! continuam verificáveis). A terceira coordenada está em [`geometria`],
//! [`grid`], na integração de [`passo`] e no ambiente da química.

pub mod geometria;
pub mod grid;
pub mod hash;
pub mod mundo;
pub mod passo;
pub mod quimica;
pub mod regras;
pub mod rng;

pub use mundo::{ConfigMundo, Evento, Mundo, Particulas};
pub use quimica::ConfigQuimica;
pub use regras::{Borda, Fisica, Interacao, Regras};

/// Versão do motor gravada em snapshots e blocos. Builds diferentes podem
/// produzir resultados diferentes de ponto flutuante; essa string permite avisar.
pub const VERSAO_MOTOR: &str = env!("CARGO_PKG_VERSION");

/// Dimensão espacial de um mundo com essa profundidade.
pub fn dimensao(profundidade: f32) -> u8 {
    if profundidade > 0.0 { 3 } else { 2 }
}
