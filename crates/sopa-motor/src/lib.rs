//! # sopa-motor
//!
//! Motor de simulação de vida artificial 2D da Sopa Primordial.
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
//! A dimensão (2D) está isolada em [`geometria`], [`grid`] e no tratamento de
//! bordas, para que um modo 3D futuro mexa só nesses pontos.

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

/// Dimensão espacial da simulação (gravada nos snapshots).
pub const DIMENSAO: u8 = 2;
