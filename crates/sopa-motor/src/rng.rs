//! Geradores de números aleatórios determinísticos.
//!
//! - [`contador`]: número aleatório como função pura de (semente, tick, id, canal).
//!   Usado dentro do tick paralelo: o valor não depende de qual thread calcula
//!   nem da ordem de execução.
//! - [`Sequencial`]: ChaCha8 com semente explícita, para gerar o mundo inicial e
//!   para decisões sequenciais.

use rand_chacha::ChaCha8Rng;
use rand_core::{Rng, SeedableRng};

/// Canais independentes do gerador por contador.
pub mod canal {
    pub const BROWNIANO: u64 = 1;
    pub const REACAO_PAR: u64 = 2;
    pub const REACAO_UNI: u64 = 3;
    pub const RAIO: u64 = 4;
    pub const FONTES: u64 = 5;
    pub const POSICAO: u64 = 6;
    pub const QUEBRA: u64 = 7;
    pub const SUMIDOURO: u64 = 8;
    /// Ruído browniano no eixo z (só em 3D).
    pub const BROWNIANO_Z: u64 = 9;
    /// Soltura de pares de bases.
    pub const PAREAMENTO: u64 = 10;
    /// Ligação guiada por molde.
    pub const LIGACAO_MOLDE: u64 = 11;
}

#[inline(always)]
fn splitmix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Mistura 64 bits em outros 64 independentes (para tirar mais números do mesmo sorteio).
#[inline(always)]
pub fn misturar(bits: u64) -> u64 {
    splitmix64(bits)
}

/// 64 bits aleatórios em função de (semente, tick, id, canal).
#[inline(always)]
pub fn contador(semente: u64, tick: u64, id: u32, canal: u64) -> u64 {
    let a = splitmix64(semente ^ canal.wrapping_mul(0xD6E8_FEB8_6659_FD93));
    let b = splitmix64(a ^ tick);
    splitmix64(b ^ (id as u64))
}

/// 64 bits aleatórios de um par não ordenado de partículas: `par(a, b) == par(b, a)`.
#[inline(always)]
pub fn par(semente: u64, tick: u64, a: u32, b: u32, canal: u64) -> u64 {
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    splitmix64(contador(semente, tick, lo, canal) ^ (hi as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// Uniforme em [0, 1) a partir de 64 bits (24 bits de precisão).
#[inline(always)]
pub fn uniforme(bits: u64) -> f32 {
    ((bits >> 40) as u32) as f32 * (1.0 / 16_777_216.0)
}

/// Dois números com distribuição normal padrão (Box-Muller) a partir de 64 bits.
#[inline(always)]
pub fn gaussianas(bits: u64) -> (f32, f32) {
    const ESCALA: f32 = 1.0 / 16_777_216.0; // 2^-24
    let u1 = (((bits >> 40) as u32) as f32 + 1.0) * ESCALA; // (0, 1]
    let u2 = (((bits >> 16) & 0xFF_FFFF) as u32) as f32 * ESCALA; // [0, 1)
    let raio = (-2.0 * libm::logf(u1)).sqrt();
    let angulo = core::f32::consts::TAU * u2;
    (raio * libm::cosf(angulo), raio * libm::sinf(angulo))
}

/// Gerador sequencial (ChaCha8) com semente explícita.
#[derive(Clone, Debug)]
pub struct Sequencial(ChaCha8Rng);

impl Sequencial {
    pub fn new(semente: u64) -> Self {
        Self(ChaCha8Rng::seed_from_u64(semente))
    }

    /// Uniforme em [0, 1) com 24 bits de precisão.
    pub fn uniforme(&mut self) -> f32 {
        (self.0.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Inteiro uniforme em [0, n).
    pub fn abaixo_de(&mut self, n: u32) -> u32 {
        ((self.0.next_u32() as u64 * n as u64) >> 32) as u32
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn contador_e_puro() {
        assert_eq!(contador(1, 2, 3, 4), contador(1, 2, 3, 4));
        assert_ne!(contador(1, 2, 3, 4), contador(1, 2, 4, 4));
    }

    #[test]
    fn sequencial_reproduz() {
        let mut a = Sequencial::new(42);
        let mut b = Sequencial::new(42);
        for _ in 0..100 {
            assert_eq!(a.uniforme().to_bits(), b.uniforme().to_bits());
        }
    }

    #[test]
    fn gaussianas_finitas() {
        for i in 0..10_000u32 {
            let (a, b) = gaussianas(contador(7, 0, i, 1));
            assert!(a.is_finite() && b.is_finite());
        }
    }
}
