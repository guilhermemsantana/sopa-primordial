//! Estado do mundo e eventos que o modificam.

use serde::{Deserialize, Serialize};

#[cfg(feature = "ts")]
use ts_rs::TS;

use crate::geometria::Espaco;
use crate::grid::Grid;
use crate::regras::{Borda, ErroRegras, Fisica, Interacao, Regras};
use crate::rng::Sequencial;

/// Configuração fixa do mundo (não muda depois da criação).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
pub struct ConfigMundo {
    pub largura: f32,
    pub altura: f32,
    pub borda: Borda,
    /// Semente explícita de toda a aleatoriedade do mundo.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub semente: u64,
}

/// Partículas em colunas (SoA). O índice `i` é a mesma partícula em todos os vetores.
/// A ordem é sempre crescente por `id`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Particulas {
    pub id: Vec<u32>,
    pub tipo: Vec<u8>,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub vx: Vec<f32>,
    pub vy: Vec<f32>,
    pub massa: Vec<f32>,
    pub energia: Vec<f32>,
    pub idade: Vec<u32>,
}

impl Particulas {
    pub fn len(&self) -> usize {
        self.id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.id.is_empty()
    }

    /// Confere que todas as colunas têm o mesmo tamanho e ids crescentes.
    pub fn consistente(&self) -> bool {
        let n = self.id.len();
        [
            self.tipo.len(),
            self.x.len(),
            self.y.len(),
            self.vx.len(),
            self.vy.len(),
            self.massa.len(),
            self.energia.len(),
            self.idade.len(),
        ]
        .iter()
        .all(|&l| l == n)
            && self.id.windows(2).all(|w| w[0] < w[1])
    }
}

/// Eventos que alteram o mundo. São aplicados numa fronteira de tick e gravados
/// na cadeia com esse tick; o replay aplica o mesmo evento no mesmo ponto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Evento {
    /// Substitui todas as regras.
    DefinirRegras { regras: Regras },
    /// Altera uma célula da matriz de interação.
    DefinirInteracao { a: u8, b: u8, interacao: Interacao },
    /// Altera a física do meio.
    DefinirFisica { fisica: Fisica },
}

/// Erros ao criar ou modificar o mundo.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ErroMundo {
    #[error("regras inválidas: {0}")]
    Regras(#[from] ErroRegras),
    #[error("tamanho do mundo inválido")]
    Tamanho,
    #[error("tipo de partícula fora da matriz: {0}")]
    Tipo(u8),
}

/// O universo simulado.
#[derive(Clone, Debug)]
pub struct Mundo {
    pub config: ConfigMundo,
    pub regras: Regras,
    /// Número de ticks já executados.
    pub tick: u64,
    /// Próximo id livre para partículas novas.
    pub proximo_id: u32,
    /// Muda sempre que partículas nascem ou morrem (o cliente não interpola nesse quadro).
    pub epoca_layout: u32,
    pub p: Particulas,
    // Estruturas auxiliares do tick: não fazem parte do estado.
    pub(crate) grid: Grid,
    pub(crate) fx: Vec<f32>,
    pub(crate) fy: Vec<f32>,
    pub(crate) ordenado: crate::passo::Ordenado,
}

impl Mundo {
    /// Cria um mundo com `n` partículas espalhadas aleatoriamente (a partir da semente).
    pub fn novo(config: ConfigMundo, regras: Regras, n: u32) -> Result<Self, ErroMundo> {
        regras.validar()?;
        if !(config.largura >= 10.0 && config.altura >= 10.0)
            || !(config.largura.is_finite() && config.altura.is_finite())
        {
            return Err(ErroMundo::Tamanho);
        }
        let mut rng = Sequencial::new(config.semente);
        let mut p = Particulas::default();
        for i in 0..n {
            p.id.push(i);
            p.tipo.push(rng.abaixo_de(regras.num_tipos as u32) as u8);
            p.x.push(rng.uniforme() * config.largura);
            p.y.push(rng.uniforme() * config.altura);
            p.vx.push(0.0);
            p.vy.push(0.0);
            p.massa.push(1.0);
            p.energia.push(1.0);
            p.idade.push(0);
        }
        Ok(Self::de_partes(config, regras, 0, n, 0, p))
    }

    /// Monta um mundo a partir de partes já existentes (ex.: snapshot).
    pub fn de_partes(
        config: ConfigMundo,
        regras: Regras,
        tick: u64,
        proximo_id: u32,
        epoca_layout: u32,
        p: Particulas,
    ) -> Self {
        Self {
            config,
            regras,
            tick,
            proximo_id,
            epoca_layout,
            p,
            grid: Grid::default(),
            fx: Vec::new(),
            fy: Vec::new(),
            ordenado: Default::default(),
        }
    }

    pub fn espaco(&self) -> Espaco {
        Espaco {
            largura: self.config.largura,
            altura: self.config.altura,
            borda: self.config.borda,
        }
    }

    /// Regras que resultariam do evento, sem alterar o mundo.
    /// Serve para validar um evento antes de gravá-lo na cadeia.
    pub fn regras_apos(&self, evento: &Evento) -> Result<Regras, ErroMundo> {
        let nova = match evento {
            Evento::DefinirRegras { regras } => {
                if let Some(&t) = self.p.tipo.iter().find(|&&t| t >= regras.num_tipos) {
                    return Err(ErroMundo::Tipo(t));
                }
                regras.clone()
            }
            Evento::DefinirInteracao { a, b, interacao } => {
                let mut nova = self.regras.clone();
                let n = nova.num_tipos;
                if *a >= n || *b >= n {
                    return Err(ErroMundo::Tipo((*a).max(*b)));
                }
                nova.matriz[*a as usize][*b as usize] = *interacao;
                nova
            }
            Evento::DefinirFisica { fisica } => {
                let mut nova = self.regras.clone();
                nova.fisica = fisica.clone();
                nova
            }
        };
        nova.validar()?;
        Ok(nova)
    }

    /// Aplica um evento. Deve ser chamado entre ticks.
    pub fn aplicar(&mut self, evento: &Evento) -> Result<(), ErroMundo> {
        self.regras = self.regras_apos(evento)?;
        Ok(())
    }

    /// Executa um tick.
    pub fn passo(&mut self) {
        crate::passo::passo(self);
    }

    /// Hash BLAKE3 do estado completo (ver [`crate::hash`]).
    pub fn hash(&self) -> [u8; 32] {
        crate::hash::hash_estado(self)
    }
}
