//! Geometria do espaço: distâncias e bordas.
//!
//! Este é um dos três lugares onde a dimensão do espaço aparece (os outros são
//! [`crate::grid`] e a integração em [`crate::passo`]).

use crate::regras::Borda;

/// Descrição do espaço contínuo onde as partículas vivem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Espaco {
    pub largura: f32,
    pub altura: f32,
    pub borda: Borda,
}

impl Espaco {
    /// Diferença `b - a` no eixo, respeitando o envolvimento toroidal quando houver.
    #[inline(always)]
    pub fn delta(&self, a: f32, b: f32, tamanho: f32) -> f32 {
        let d = b - a;
        match self.borda {
            Borda::Toroidal => {
                let meio = tamanho * 0.5;
                if d > meio {
                    d - tamanho
                } else if d < -meio {
                    d + tamanho
                } else {
                    d
                }
            }
            Borda::Paredes => d,
        }
    }

    /// Vetor de `a` até `b` (dx, dy).
    #[inline(always)]
    pub fn vetor(&self, ax: f32, ay: f32, bx: f32, by: f32) -> (f32, f32) {
        (
            self.delta(ax, bx, self.largura),
            self.delta(ay, by, self.altura),
        )
    }

    /// Aplica a borda a uma coordenada e à velocidade correspondente.
    /// Devolve a nova (posição, velocidade).
    #[inline(always)]
    pub fn aplicar_borda(&self, pos: f32, vel: f32, tamanho: f32) -> (f32, f32) {
        match self.borda {
            Borda::Toroidal => {
                let mut p = pos;
                if p < 0.0 {
                    p += tamanho;
                } else if p >= tamanho {
                    p -= tamanho;
                }
                // Velocidades muito altas podem atravessar mais de uma largura.
                if !(0.0..tamanho).contains(&p) {
                    p = p.rem_euclid(tamanho);
                    if p >= tamanho {
                        p = 0.0;
                    }
                }
                (p, vel)
            }
            Borda::Paredes => {
                let mut p = pos;
                let mut v = vel;
                if p < 0.0 {
                    p = -p;
                    v = -v;
                } else if p > tamanho {
                    p = 2.0 * tamanho - p;
                    v = -v;
                }
                // Garante que fique dentro mesmo com saltos enormes.
                p = p.clamp(0.0, tamanho);
                (p, v)
            }
        }
    }
}
