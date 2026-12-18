//! Estado do mundo e eventos que o modificam.

use serde::{Deserialize, Serialize};

#[cfg(feature = "ts")]
use ts_rs::TS;

use crate::geometria::Espaco;
use crate::grid::Grid;
use crate::quimica::{self, ConfigQuimica, EstadoQuimica, MORTO, Quimica};
use crate::regras::{Borda, ErroRegras, Fisica, Interacao, Regras};
use crate::rng::Sequencial;

fn e_zero(v: &f32) -> bool {
    *v == 0.0
}

/// Configuração fixa do mundo (não muda depois da criação).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(TS))]
pub struct ConfigMundo {
    pub largura: f32,
    pub altura: f32,
    /// Profundidade (eixo z). 0 = mundo 2D (não aparece no JSON, então
    /// universos 2D antigos mantêm o mesmo hash).
    #[serde(default, skip_serializing_if = "e_zero")]
    #[cfg_attr(feature = "ts", ts(as = "Option<f32>", optional))]
    pub profundidade: f32,
    pub borda: Borda,
    /// Semente explícita de toda a aleatoriedade do mundo.
    #[cfg_attr(feature = "ts", ts(type = "number"))]
    pub semente: u64,
}

/// Partículas em colunas (SoA). O índice `i` é a mesma partícula em todos os vetores.
/// A ordem do vetor é a ordem canônica (ids não precisam ser crescentes:
/// vagas de partículas mortas são reaproveitadas).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Particulas {
    pub id: Vec<u32>,
    pub tipo: Vec<u8>,
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    /// Profundidade (sempre 0 em 2D).
    pub z: Vec<f32>,
    pub vx: Vec<f32>,
    pub vy: Vec<f32>,
    pub vz: Vec<f32>,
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

    /// Confere que todas as colunas têm o mesmo tamanho.
    pub fn consistente(&self) -> bool {
        let n = self.id.len();
        [
            self.tipo.len(),
            self.x.len(),
            self.y.len(),
            self.z.len(),
            self.vx.len(),
            self.vy.len(),
            self.vz.len(),
            self.massa.len(),
            self.energia.len(),
            self.idade.len(),
        ]
        .iter()
        .all(|&l| l == n)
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
    /// Intervenção (modo química): coloca moléculas num disco (numa esfera, em
    /// 3D). Fica visível na cadeia, então nunca se confunde com algo que surgiu
    /// sozinho.
    Injetar {
        especie: String,
        quantidade: u32,
        x: f32,
        y: f32,
        /// Profundidade do centro (só em 3D).
        #[serde(default, skip_serializing_if = "e_zero")]
        #[cfg_attr(feature = "ts", ts(as = "Option<f32>", optional))]
        z: f32,
        raio: f32,
    },
    /// Marco observado pelo servidor (ex.: a transição para a fase 2). Não
    /// muda o mundo: fica na cadeia para o histórico e o replay o ignora.
    Marco { nome: String, descricao: String },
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
    #[error("configuração da química: {0}")]
    Config(#[from] crate::quimica::ErroConfig),
    #[error("{0}")]
    Invalido(String),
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
    /// Química (espécies, ambiente, energia, reações). `None` = modo livre.
    pub quimica: Option<Box<Quimica>>,
    // Estruturas auxiliares do tick: não fazem parte do estado.
    pub(crate) grid: Grid,
    pub(crate) fx: Vec<f32>,
    pub(crate) fy: Vec<f32>,
    pub(crate) fz: Vec<f32>,
    pub(crate) ordenado: crate::passo::Ordenado,
}

impl Mundo {
    /// Cria um mundo com `n` partículas espalhadas aleatoriamente (a partir da semente).
    pub fn novo(config: ConfigMundo, regras: Regras, n: u32) -> Result<Self, ErroMundo> {
        regras.validar()?;
        if !(config.largura >= 10.0 && config.altura >= 10.0)
            || !(config.largura.is_finite() && config.altura.is_finite())
            || !(config.profundidade == 0.0
                || (config.profundidade >= 10.0 && config.profundidade.is_finite()))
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
            p.z.push(if config.profundidade > 0.0 {
                rng.uniforme() * config.profundidade
            } else {
                0.0
            });
            p.vx.push(0.0);
            p.vy.push(0.0);
            p.vz.push(0.0);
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
            quimica: None,
            grid: Grid::default(),
            fx: Vec::new(),
            fy: Vec::new(),
            fz: Vec::new(),
            ordenado: Default::default(),
        }
    }

    /// Cria um mundo químico a partir da configuração (posições vêm da semente).
    pub fn quimico(cfg: ConfigQuimica) -> Result<Self, ErroMundo> {
        cfg.validar()?;
        let regras = quimica::propriedades::regras(&cfg);
        regras.validar()?;
        let config = ConfigMundo {
            largura: cfg.mundo.largura,
            altura: cfg.mundo.altura,
            profundidade: cfg.mundo.profundidade,
            borda: match cfg.ambiente.modo {
                quimica::config::ModoAmbiente::Costa => Borda::Paredes,
                quimica::config::ModoAmbiente::Uniforme => Borda::Toroidal,
            },
            semente: cfg.mundo.semente,
        };
        let estado = EstadoQuimica {
            balanco: Default::default(),
            contagem_reacoes: vec![0; cfg.reacoes.len()],
            contagem_ligacoes: vec![[0, 0]; cfg.ligacoes.len()],
            ultimo_raio: None,
            pareamento: Default::default(),
            linhagens: Default::default(),
            config: cfg,
        };
        let mut q = Quimica::nova(estado, Vec::new(), Vec::new());
        let mut rng = Sequencial::new(config.semente ^ 0x0051_5549_4D49_4341); // "QUIMICA"
        let mut p = Particulas::default();
        let amb = &q.amb;
        let inercia = &q.tab.inercia;
        let mut lig: Vec<[u32; 2]> = Vec::new();
        let tres_d = config.profundidade > 0.0;
        for ini in &q.estado.config.inicial {
            let molde = q.estado.config.molde(&ini.especie).expect("validado");
            let zona = quimica::ambiente::indice_zona(&ini.zona);
            let celulas: Vec<usize> = (0..amb.num_celulas())
                .filter(|&c| zona.is_none_or(|z| amb.zona[c] == z))
                .collect();
            if celulas.is_empty() {
                return Err(ErroMundo::Invalido(format!(
                    "inicial: a zona '{}' não existe neste ambiente",
                    ini.zona
                )));
            }
            for _ in 0..ini.quantidade {
                let c = celulas[rng.abaixo_de(celulas.len() as u32) as usize] as u32;
                let [cx, cy, cz] = amb.coordenadas(c as usize);
                let x0 = (cx as f32 + rng.uniforme()) * amb.tam_x;
                let y0 = (cy as f32 + rng.uniforme()) * amb.tam_y;
                let z0 = if tres_d {
                    (cz as f32 + rng.uniforme()) * amb.tam_z
                } else {
                    0.0
                };
                let ang = core::f32::consts::TAU * rng.uniforme();
                let (mut dx, mut dy, mut dz) = (libm::cosf(ang), libm::sinf(ang), 0.0);
                if tres_d {
                    dz = 2.0 * rng.uniforme() - 1.0;
                    let r = (1.0 - dz * dz).max(0.0).sqrt();
                    dx *= r;
                    dy *= r;
                }
                let mut d = 0.0;
                for (k, &t) in molde.iter().enumerate() {
                    if k > 0 {
                        d += q.tab.raio[molde[k - 1] as usize] + q.tab.raio[t as usize];
                    }
                    p.id.push(p.id.len() as u32);
                    p.tipo.push(t);
                    p.x.push((x0 + d * dx).clamp(0.0, config.largura));
                    p.y.push((y0 + d * dy).clamp(0.0, config.altura));
                    p.z.push((z0 + d * dz).clamp(0.0, config.profundidade));
                    p.vx.push(0.0);
                    p.vy.push(0.0);
                    p.vz.push(0.0);
                    p.massa.push(inercia[t as usize]);
                    p.energia.push(1.0);
                    p.idade.push(0);
                    lig.push([quimica::ligacoes::NENHUMA; 2]);
                    if k > 0 {
                        let n = lig.len();
                        quimica::ligacoes::ligar(&mut lig, n - 2, n - 1);
                    }
                }
            }
        }
        q.lig = lig;
        q.normalizar_direcao_com(&p.tipo);
        q.estado.balanco.massa_inicial = q.massa_particulas(&p);
        let n = p.len() as u32;
        let mut m = Self::de_partes(config, regras, 0, n, 0, p);
        m.quimica = Some(Box::new(q));
        Ok(m)
    }

    /// Partículas vivas (sem contar vagas de mortas).
    pub fn num_vivas(&self) -> usize {
        self.p.tipo.iter().filter(|&&t| t != MORTO).count()
    }

    pub fn espaco(&self) -> Espaco {
        Espaco {
            largura: self.config.largura,
            altura: self.config.altura,
            profundidade: self.config.profundidade,
            borda: self.config.borda,
        }
    }

    /// Regras que resultariam do evento, sem alterar o mundo.
    /// Serve para validar um evento antes de gravá-lo na cadeia.
    pub fn regras_apos(&self, evento: &Evento) -> Result<Regras, ErroMundo> {
        if self.quimica.is_some()
            && matches!(
                evento,
                Evento::DefinirRegras { .. } | Evento::DefinirInteracao { .. }
            )
        {
            return Err(ErroMundo::Invalido(
                "no modo química as forças vêm das propriedades das espécies".into(),
            ));
        }
        let nova = match evento {
            Evento::Injetar {
                especie,
                quantidade,
                x,
                y,
                z,
                raio,
            } => {
                let q = self.quimica.as_ref().ok_or_else(|| {
                    ErroMundo::Invalido("injetar só existe no modo química".into())
                })?;
                if q.config().molde(especie).is_none() {
                    return Err(ErroMundo::Invalido(format!(
                        "espécie desconhecida: {especie}"
                    )));
                }
                if *quantidade == 0 || *quantidade > 5_000 {
                    return Err(ErroMundo::Invalido("quantidade entre 1 e 5000".into()));
                }
                if !(x.is_finite()
                    && y.is_finite()
                    && z.is_finite()
                    && raio.is_finite()
                    && *raio >= 0.0)
                {
                    return Err(ErroMundo::Invalido("posição inválida".into()));
                }
                self.regras.clone()
            }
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
            Evento::Marco { .. } => self.regras.clone(),
        };
        nova.validar()?;
        Ok(nova)
    }

    /// Aplica um evento. Deve ser chamado entre ticks.
    pub fn aplicar(&mut self, evento: &Evento) -> Result<(), ErroMundo> {
        self.regras = self.regras_apos(evento)?;
        if let Evento::Injetar {
            especie,
            quantidade,
            x,
            y,
            z,
            raio,
        } = evento
            && let Some(q) = self.quimica.as_mut()
        {
            let molde = q.config().molde(especie).expect("validado acima");
            let (semente, tick) = (self.config.semente, self.tick);
            q.injetar(
                &mut self.p,
                &mut self.proximo_id,
                &molde,
                *quantidade,
                [*x, *y, *z],
                *raio,
                semente,
                tick,
            );
            self.epoca_layout = self.epoca_layout.wrapping_add(1);
        }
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
