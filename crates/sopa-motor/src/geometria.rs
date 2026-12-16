//! Geometria do espaço: distâncias e bordas.
//!
//! O espaço tem três eixos: x (largura), y (altura, cresce para baixo) e z
//! (profundidade). Com `profundidade == 0` o mundo é 2D: z fica sempre 0 e as
//! contas dão exatamente os mesmos bits que antes do 3D existir.

use crate::regras::Borda;

/// Descrição do espaço contínuo onde as partículas vivem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Espaco {
    pub largura: f32,
    pub altura: f32,
    /// 0 = mundo 2D.
    pub profundidade: f32,
    pub borda: Borda,
}

impl Espaco {
    /// O mundo tem profundidade?
    #[inline(always)]
    pub fn tres_d(&self) -> bool {
        self.profundidade > 0.0
    }

    /// Diferença `b - a` num eixo, dando a volta se `envolve`.
    #[inline(always)]
    pub fn delta(envolve: bool, a: f32, b: f32, tamanho: f32) -> f32 {
        let d = b - a;
        if envolve {
            let meio = tamanho * 0.5;
            if d > meio {
                d - tamanho
            } else if d < -meio {
                d + tamanho
            } else {
                d
            }
        } else {
            d
        }
    }

    /// Vetor de `a` até `b` no plano (dx, dy).
    #[inline(always)]
    pub fn vetor(&self, ax: f32, ay: f32, bx: f32, by: f32) -> (f32, f32) {
        (
            Self::delta(self.borda.envolve_x(), ax, bx, self.largura),
            Self::delta(self.borda.envolve_y(), ay, by, self.altura),
        )
    }

    /// Vetor de `a` até `b` (dx, dy, dz). Em 2D, dz = 0.
    #[inline(always)]
    pub fn vetor3(&self, a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        let (dx, dy) = self.vetor(a[0], a[1], b[0], b[1]);
        let dz = if self.tres_d() {
            Self::delta(self.borda.envolve_z(), a[2], b[2], self.profundidade)
        } else {
            0.0
        };
        [dx, dy, dz]
    }

    /// Aplica a borda no eixo x.
    #[inline(always)]
    pub fn borda_x(&self, pos: f32, vel: f32) -> (f32, f32) {
        Self::aplicar_borda(self.borda.envolve_x(), pos, vel, self.largura)
    }

    /// Aplica a borda no eixo y.
    #[inline(always)]
    pub fn borda_y(&self, pos: f32, vel: f32) -> (f32, f32) {
        Self::aplicar_borda(self.borda.envolve_y(), pos, vel, self.altura)
    }

    /// Aplica a borda no eixo z (só chame em 3D).
    #[inline(always)]
    pub fn borda_z(&self, pos: f32, vel: f32) -> (f32, f32) {
        Self::aplicar_borda(self.borda.envolve_z(), pos, vel, self.profundidade)
    }

    /// Aplica a borda a uma coordenada e à velocidade correspondente.
    /// Devolve a nova (posição, velocidade).
    #[inline(always)]
    pub fn aplicar_borda(envolve: bool, pos: f32, vel: f32, tamanho: f32) -> (f32, f32) {
        match envolve {
            true => {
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
            false => {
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

/// Direção unitária sorteada a partir de 64 bits aleatórios.
/// Em 2D usa só o ângulo (os mesmos bits de antes do 3D); em 3D, uniforme na esfera.
#[inline(always)]
pub fn direcao(bits: u64, tres_d: bool) -> [f32; 3] {
    let ang = core::f32::consts::TAU * crate::rng::uniforme(bits);
    let (c, s) = (libm::cosf(ang), libm::sinf(ang));
    if !tres_d {
        return [c, s, 0.0];
    }
    let z = 2.0 * crate::rng::uniforme(crate::rng::misturar(bits)) - 1.0;
    let r = (1.0 - z * z).max(0.0).sqrt();
    [r * c, r * s, z]
}
