//! Mapa de ambiente: zonas, temperatura, UV e atividade da água por célula.
//!
//! O mapa é gerado da configuração (nada sorteado). Só a água das poças muda
//! com o tempo, num ciclo de molhar e secar.

use super::config::{ConfigQuimica, ModoAmbiente, ZONAS};

pub const ATMOSFERA: u8 = 0;
pub const POCA: u8 = 1;
pub const ARGILA: u8 = 2;
pub const OCEANO: u8 = 3;
pub const FONTE: u8 = 4;
pub const UNIFORME: u8 = 5;

pub fn indice_zona(nome: &str) -> Option<u8> {
    ZONAS.iter().position(|&z| z == nome).map(|i| i as u8)
}

#[derive(Clone, Debug, Default)]
pub struct Ambiente {
    pub colunas: u32,
    pub linhas: u32,
    pub tam_x: f32,
    pub tam_y: f32,
    pub zona: Vec<u8>,
    pub temperatura: Vec<f32>,
    pub uv: Vec<f32>,
    agua_base: Vec<f32>,
    /// Atividade da água neste tick.
    pub agua: Vec<f32>,
    /// y da superfície da água (0 no modo uniforme).
    pub superficie: f32,
    /// Se x dá a volta (modo uniforme). A costa tem paredes nas laterais:
    /// a praia fica à esquerda e o mar aberto termina na parede da direita.
    pub envolve_x: bool,
    periodo: u32,
    agua_min: f32,
}

impl Ambiente {
    pub fn novo(cfg: &ConfigQuimica) -> Self {
        let a = &cfg.ambiente;
        let (largura, altura) = (cfg.mundo.largura, cfg.mundo.altura);
        let colunas = ((largura / a.celula).round() as u32).max(1);
        let linhas = ((altura / a.celula).round() as u32).max(1);
        let tam_x = largura / colunas as f32;
        let tam_y = altura / linhas as f32;
        let n = (colunas * linhas) as usize;
        let mut amb = Self {
            colunas,
            linhas,
            tam_x,
            tam_y,
            zona: vec![UNIFORME; n],
            temperatura: vec![0.0; n],
            uv: vec![0.0; n],
            agua_base: vec![1.0; n],
            agua: vec![1.0; n],
            superficie: 0.0,
            envolve_x: matches!(a.modo, ModoAmbiente::Uniforme),
            periodo: a.poca_periodo.max(1),
            agua_min: a.poca_agua_min,
        };
        let props = |z: u8| &a.zonas[ZONAS[z as usize]];
        match a.modo {
            ModoAmbiente::Uniforme => {
                let z = props(UNIFORME);
                amb.temperatura.fill(z.temperatura);
                amb.uv.fill(z.uv);
                amb.agua_base.fill(z.agua);
            }
            ModoAmbiente::Costa => {
                amb.superficie = a.superficie;
                let t_oceano = props(OCEANO).temperatura;
                let t_fonte = props(FONTE).temperatura;
                for cy in 0..linhas {
                    for cx in 0..colunas {
                        let c = (cy * colunas + cx) as usize;
                        let x = (cx as f32 + 0.5) * tam_x;
                        let y = (cy as f32 + 0.5) * tam_y;
                        let prof = y - a.superficie;
                        // Distância horizontal até a fonte mais próxima.
                        let dist_fonte = a
                            .fontes_x
                            .iter()
                            .map(|&fx| (x - fx).abs())
                            .fold(f32::INFINITY, f32::min);
                        let z = if prof < 0.0 {
                            ATMOSFERA
                        } else if x < a.praia_largura && prof < a.poca_profundidade {
                            POCA
                        } else if x < a.praia_largura
                            && prof < a.poca_profundidade + a.argila_espessura
                        {
                            ARGILA
                        } else if y > altura - a.fonte_altura && dist_fonte < a.fonte_largura * 0.5
                        {
                            FONTE
                        } else {
                            OCEANO
                        };
                        let p = props(z);
                        amb.zona[c] = z;
                        amb.agua_base[c] = p.agua;
                        amb.uv[c] = if z == ATMOSFERA {
                            p.uv
                        } else {
                            p.uv * libm::expf(-prof / a.uv_escala_profundidade.max(1.0))
                        };
                        // Perto das fontes a água esquenta: decai com a distância
                        // à boca da fonte (fundo do mundo, x da fonte).
                        amb.temperatura[c] = if z == OCEANO {
                            let dy = altura - y;
                            let d = (dist_fonte * dist_fonte + dy * dy).sqrt();
                            let escala = a.fonte_largura.max(1.0);
                            t_oceano + (t_fonte - t_oceano) * libm::expf(-d / escala)
                        } else {
                            p.temperatura
                        };
                    }
                }
            }
        }
        amb.agua.clone_from(&amb.agua_base);
        amb
    }

    pub fn num_celulas(&self) -> usize {
        self.zona.len()
    }

    #[inline(always)]
    pub fn celula(&self, x: f32, y: f32) -> usize {
        let cx = ((x / self.tam_x) as u32).min(self.colunas - 1);
        let cy = ((y / self.tam_y) as u32).min(self.linhas - 1);
        (cy * self.colunas + cx) as usize
    }

    /// Atualiza a água das poças para o tick: cosseno entre a base (molhado) e o mínimo.
    pub fn atualizar(&mut self, tick: u64) {
        let fase = (tick % self.periodo as u64) as f32 / self.periodo as f32;
        let molhado = 0.5 + 0.5 * libm::cosf(core::f32::consts::TAU * fase);
        for c in 0..self.zona.len() {
            if self.zona[c] == POCA {
                let base = self.agua_base[c];
                self.agua[c] = self.agua_min + (base - self.agua_min) * molhado;
            }
        }
    }
}
