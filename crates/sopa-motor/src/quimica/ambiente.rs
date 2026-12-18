//! Mapa de ambiente: zonas, temperatura, UV e atividade da água por célula.
//!
//! Em 3D o mapa tem camadas em z. A costa é a mesma fatia vertical estendida
//! em profundidade (praia, poças e argila à esquerda, mar à direita), e as
//! fontes hidrotermais viram chaminés: cilindros no fundo, em (x, z).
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
    /// Camadas em z (1 em 2D).
    pub camadas: u32,
    pub tam_x: f32,
    pub tam_y: f32,
    /// Espessura da camada (1 em 2D, onde z é sempre 0).
    pub tam_z: f32,
    /// O mundo tem profundidade?
    pub tres_d: bool,
    /// Profundidade do mundo (0 em 2D).
    pub profundidade: f32,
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
    /// y onde ficam as moléculas adsorvidas na argila (logo abaixo do fundo das poças).
    pub plano_argila: f32,
    /// Força que as puxa para esse plano (0 = desligada; só em 3D).
    pub forca_argila: f32,
    periodo: u32,
    agua_min: f32,
}

impl Ambiente {
    pub fn novo(cfg: &ConfigQuimica) -> Self {
        let a = &cfg.ambiente;
        let (largura, altura) = (cfg.mundo.largura, cfg.mundo.altura);
        let profundidade = cfg.mundo.profundidade;
        let tres_d = profundidade > 0.0;
        let colunas = ((largura / a.celula).round() as u32).max(1);
        let linhas = ((altura / a.celula).round() as u32).max(1);
        let camadas = if tres_d {
            ((profundidade / a.celula).round() as u32).max(1)
        } else {
            1
        };
        let tam_x = largura / colunas as f32;
        let tam_y = altura / linhas as f32;
        let tam_z = if tres_d {
            profundidade / camadas as f32
        } else {
            1.0
        };
        let n = (colunas * linhas * camadas) as usize;
        // Fontes em (x, z); em 2D o z não conta.
        let fontes: Vec<(f32, f32)> = a
            .fontes_x
            .iter()
            .enumerate()
            .map(|(k, &fx)| (fx, a.fontes_z.get(k).copied().unwrap_or(profundidade * 0.5)))
            .collect();
        let mut amb = Self {
            colunas,
            linhas,
            camadas,
            tam_x,
            tam_y,
            tam_z,
            tres_d,
            profundidade,
            zona: vec![UNIFORME; n],
            temperatura: vec![0.0; n],
            uv: vec![0.0; n],
            agua_base: vec![1.0; n],
            agua: vec![1.0; n],
            superficie: 0.0,
            envolve_x: matches!(a.modo, ModoAmbiente::Uniforme),
            plano_argila: 0.0,
            forca_argila: 0.0,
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
                if tres_d {
                    amb.plano_argila = a.superficie + a.poca_profundidade + 3.0;
                    amb.forca_argila = a.argila_superficie;
                }
                let t_oceano = props(OCEANO).temperatura;
                let t_fonte = props(FONTE).temperatura;
                for cz in 0..camadas {
                    for cy in 0..linhas {
                        for cx in 0..colunas {
                            let c = ((cz * linhas + cy) * colunas + cx) as usize;
                            let x = (cx as f32 + 0.5) * tam_x;
                            let y = (cy as f32 + 0.5) * tam_y;
                            let z = (cz as f32 + 0.5) * tam_z;
                            let prof = y - a.superficie;
                            // Distância horizontal até a fonte mais próxima
                            // (no plano x-z, em 3D).
                            let dist_fonte = fontes
                                .iter()
                                .map(|&(fx, fz)| {
                                    if tres_d {
                                        let (dx, dz) = (x - fx, z - fz);
                                        (dx * dx + dz * dz).sqrt()
                                    } else {
                                        (x - fx).abs()
                                    }
                                })
                                .fold(f32::INFINITY, f32::min);
                            let z = if prof < 0.0 {
                                ATMOSFERA
                            } else if x < a.praia_largura && prof < a.poca_profundidade {
                                POCA
                            } else if x < a.praia_largura
                                && prof < a.poca_profundidade + a.argila_espessura
                            {
                                ARGILA
                            } else if y > altura - a.fonte_altura
                                && dist_fonte < a.fonte_largura * 0.5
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
        }
        amb.agua.clone_from(&amb.agua_base);
        amb
    }

    pub fn num_celulas(&self) -> usize {
        self.zona.len()
    }

    /// Célula que contém o ponto (em 2D, z é sempre 0).
    #[inline(always)]
    pub fn celula(&self, x: f32, y: f32, z: f32) -> usize {
        let cx = ((x / self.tam_x) as u32).min(self.colunas - 1);
        let cy = ((y / self.tam_y) as u32).min(self.linhas - 1);
        let cz = ((z / self.tam_z) as u32).min(self.camadas - 1);
        ((cz * self.linhas + cy) * self.colunas + cx) as usize
    }

    /// Coordenadas inteiras (cx, cy, cz) da célula `c`.
    #[inline(always)]
    pub fn coordenadas(&self, c: usize) -> [u32; 3] {
        let c = c as u32;
        let plano = self.colunas * self.linhas;
        [c % self.colunas, (c % plano) / self.colunas, c / plano]
    }

    /// Quão seca está a célula da poça agora: 0 molhada, 1 no mínimo de água.
    pub fn secura(&self, c: usize) -> f32 {
        let base = self.agua_base[c];
        if base <= self.agua_min {
            return 0.0;
        }
        ((base - self.agua[c]) / (base - self.agua_min)).clamp(0.0, 1.0)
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
