//! Regras do universo: matriz de interação e física do meio.
//!
//! Tudo aqui é serializável em JSON. As regras fazem parte do estado (entram no
//! hash) e toda mudança vira um evento na cadeia.

use serde::{Deserialize, Serialize};

#[cfg(feature = "ts")]
use ts_rs::TS;

/// Comportamento nas bordas do mundo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(rename_all = "snake_case")]
pub enum Borda {
    /// O mundo se fecha sobre si mesmo (sair pela direita = entrar pela esquerda).
    Toroidal,
    /// Paredes refletoras.
    Paredes,
    /// Toroidal só na horizontal; paredes em cima e embaixo (a fatia de costa).
    ToroX,
}

impl Borda {
    /// O eixo x dá a volta?
    pub fn envolve_x(self) -> bool {
        matches!(self, Borda::Toroidal | Borda::ToroX)
    }
    /// O eixo y dá a volta?
    pub fn envolve_y(self) -> bool {
        matches!(self, Borda::Toroidal)
    }
    /// O eixo z (profundidade, só em 3D) dá a volta?
    pub fn envolve_z(self) -> bool {
        matches!(self, Borda::Toroidal)
    }
}

/// Interação que uma partícula do tipo `a` sente por causa de uma do tipo `b`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
pub struct Interacao {
    /// Intensidade entre -1 (repulsão) e 1 (atração).
    pub forca: f32,
    /// Raio de alcance, em unidades do mundo.
    pub raio: f32,
}

/// Parâmetros físicos do meio.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
pub struct Fisica {
    /// Passo de tempo fixo (segundos simulados por tick).
    pub dt: f32,
    /// Meia-vida da velocidade por atrito (segundos). Menor = meio mais viscoso.
    pub meia_vida_atrito: f32,
    /// Multiplicador geral das forças da matriz.
    pub fator_forca: f32,
    /// Fração do raio onde atua o núcleo repulsivo universal (0..1).
    pub raio_nucleo: f32,
    /// Temperatura: amplitude do ruído browniano. 0 = sem ruído.
    pub temperatura: f32,
}

impl Default for Fisica {
    fn default() -> Self {
        Self {
            dt: 0.02,
            meia_vida_atrito: 0.04,
            fator_forca: 10.0,
            raio_nucleo: 0.3,
            temperatura: 2.0,
        }
    }
}

/// Conjunto completo de regras do universo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
pub struct Regras {
    /// Número de tipos de partícula.
    pub num_tipos: u8,
    /// Matriz `num_tipos x num_tipos`, linha = tipo que sente a força.
    pub matriz: Vec<Vec<Interacao>>,
    pub fisica: Fisica,
}

/// Erros de validação de regras.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ErroRegras {
    #[error("a matriz precisa ser {0}x{0}")]
    MatrizMalFormada(u8),
    #[error("número de tipos deve estar entre 1 e 254")]
    NumTipos,
    #[error("parâmetro fora do intervalo: {0}")]
    ForaDoIntervalo(&'static str),
}

impl Regras {
    /// Maior raio de interação da matriz (define o tamanho da célula do grid).
    pub fn raio_maximo(&self) -> f32 {
        let mut r: f32 = 0.0;
        for linha in &self.matriz {
            for i in linha {
                r = r.max(i.raio);
            }
        }
        r
    }

    /// Interação que `a` sente por causa de `b`.
    #[inline(always)]
    pub fn interacao(&self, a: u8, b: u8) -> Interacao {
        self.matriz[a as usize][b as usize]
    }

    /// Valida formato e intervalos seguros.
    pub fn validar(&self) -> Result<(), ErroRegras> {
        if self.num_tipos == 0 || self.num_tipos > 254 {
            return Err(ErroRegras::NumTipos);
        }
        let n = self.num_tipos as usize;
        if self.matriz.len() != n || self.matriz.iter().any(|l| l.len() != n) {
            return Err(ErroRegras::MatrizMalFormada(self.num_tipos));
        }
        for linha in &self.matriz {
            for i in linha {
                if !(-1.0..=1.0).contains(&i.forca) || !i.forca.is_finite() {
                    return Err(ErroRegras::ForaDoIntervalo("matriz.forca (-1 a 1)"));
                }
                if !(i.raio > 0.0 && i.raio <= 500.0) {
                    return Err(ErroRegras::ForaDoIntervalo("matriz.raio (0 a 500)"));
                }
            }
        }
        let f = &self.fisica;
        if !(f.dt > 0.0 && f.dt <= 0.1) {
            return Err(ErroRegras::ForaDoIntervalo("fisica.dt (0 a 0,1)"));
        }
        if !(f.meia_vida_atrito > 0.0 && f.meia_vida_atrito <= 10.0) {
            return Err(ErroRegras::ForaDoIntervalo(
                "fisica.meia_vida_atrito (0 a 10)",
            ));
        }
        if !(f.fator_forca >= 0.0 && f.fator_forca <= 100.0) {
            return Err(ErroRegras::ForaDoIntervalo("fisica.fator_forca (0 a 100)"));
        }
        if !(f.raio_nucleo > 0.0 && f.raio_nucleo < 1.0) {
            return Err(ErroRegras::ForaDoIntervalo("fisica.raio_nucleo (0 a 1)"));
        }
        if !(f.temperatura >= 0.0 && f.temperatura <= 1000.0) {
            return Err(ErroRegras::ForaDoIntervalo("fisica.temperatura (0 a 1000)"));
        }
        Ok(())
    }

    /// Regras aleatórias no estilo Particle Life, derivadas só da semente.
    pub fn aleatorias(semente: u64, num_tipos: u8, raio: f32) -> Self {
        let mut rng = crate::rng::Sequencial::new(semente ^ 0x5245_4752_4153); // "REGRAS"
        let n = num_tipos as usize;
        let matriz = (0..n)
            .map(|_| {
                (0..n)
                    .map(|_| Interacao {
                        forca: rng.uniforme() * 2.0 - 1.0,
                        raio,
                    })
                    .collect()
            })
            .collect();
        Self {
            num_tipos,
            matriz,
            fisica: Fisica::default(),
        }
    }
}
