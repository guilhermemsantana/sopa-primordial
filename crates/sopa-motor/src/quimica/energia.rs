//! Campo de energia livre local num grid grosso (o mesmo do ambiente).
//!
//! Fontes: raios (pontuais, intensos, na atmosfera), UV (decai com a
//! profundidade) e fontes hidrotermais (contínuas). A energia se difunde para
//! as vizinhas e se dissipa. Reações endérgicas consomem dela; exérgicas devolvem.

use serde::{Deserialize, Serialize};

use super::ambiente::{Ambiente, FONTE};
use super::config::CfgEnergia;
use crate::rng;

/// Um raio que caiu (para a interface mostrar o clarão).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Raio {
    pub tick: u64,
    pub x: f32,
    pub y: f32,
    /// Profundidade do clarão (só em 3D).
    #[serde(default, skip_serializing_if = "zero")]
    pub z: f32,
}

fn zero(v: &f32) -> bool {
    *v == 0.0
}

pub fn atualizar(
    e: &mut Vec<f32>,
    temp: &mut Vec<f32>,
    amb: &Ambiente,
    cfg: &CfgEnergia,
    largura: f32,
    semente: u64,
    tick: u64,
) -> Option<Raio> {
    let n = amb.num_celulas();
    e.resize(n, 0.0);
    if let Some(fixa) = cfg.fixa {
        e.fill(fixa);
        return None;
    }
    for ((v, &uv), &zona) in e.iter_mut().zip(&amb.uv).zip(&amb.zona) {
        *v += cfg.uv_energia * uv;
        if zona == FONTE {
            *v += cfg.fonte_energia;
        }
    }

    // Raio: momento e lugar vêm da semente (tempestades são estocásticas;
    // a semente as torna reprodutíveis).
    let mut raio = None;
    if rng::uniforme(rng::contador(semente, tick, 0, rng::canal::RAIO)) < cfg.raio_probabilidade {
        let topo = if amb.superficie > 0.0 {
            amb.superficie
        } else {
            amb.tam_y * amb.linhas as f32
        };
        let x = rng::uniforme(rng::contador(semente, tick, 1, rng::canal::RAIO)) * largura;
        let y = rng::uniforme(rng::contador(semente, tick, 2, rng::canal::RAIO)) * topo;
        let z = if amb.tres_d {
            rng::uniforme(rng::contador(semente, tick, 3, rng::canal::RAIO)) * amb.profundidade
        } else {
            0.0
        };
        let alcance2 = cfg.raio_alcance * cfg.raio_alcance;
        let mut atingidas: Vec<usize> = Vec::new();
        for cz in 0..amb.camadas {
            let dz = if amb.tres_d {
                (cz as f32 + 0.5) * amb.tam_z - z
            } else {
                0.0
            };
            for cy in 0..amb.linhas {
                for cx in 0..amb.colunas {
                    let px = (cx as f32 + 0.5) * amb.tam_x;
                    let py = (cy as f32 + 0.5) * amb.tam_y;
                    let dx = {
                        let d = (px - x).abs();
                        if amb.envolve_x { d.min(largura - d) } else { d }
                    };
                    let dy = py - y;
                    if dx * dx + dy * dy + dz * dz <= alcance2 {
                        atingidas.push(((cz * amb.linhas + cy) * amb.colunas + cx) as usize);
                    }
                }
            }
        }
        if atingidas.is_empty() {
            atingidas.push(amb.celula(x, y, z));
        }
        let parte = cfg.raio_energia / atingidas.len() as f32;
        for c in atingidas {
            e[c] += parte;
        }
        raio = Some(Raio { tick, x, y, z });
    }

    // Difusão explícita: y tem paredes; x dá a volta só no modo uniforme.
    // Ordem fixa de soma.
    if cfg.difusao > 0.0 {
        temp.clear();
        temp.extend_from_slice(e);
        let (cols, lins, cams) = (
            amb.colunas as usize,
            amb.linhas as usize,
            amb.camadas as usize,
        );
        let plano = cols * lins;
        for cz in 0..cams {
            for cy in 0..lins {
                for cx in 0..cols {
                    let linha = cz * plano + cy * cols;
                    let c = linha + cx;
                    let mut fluxo = 0.0;
                    if cx > 0 || amb.envolve_x {
                        fluxo += temp[linha + (cx + cols - 1) % cols] - temp[c];
                    }
                    if cx + 1 < cols || amb.envolve_x {
                        fluxo += temp[linha + (cx + 1) % cols] - temp[c];
                    }
                    if cy > 0 {
                        fluxo += temp[c - cols] - temp[c];
                    }
                    if cy + 1 < lins {
                        fluxo += temp[c + cols] - temp[c];
                    }
                    // Profundidade: na costa, paredes na frente e atrás; no
                    // modo uniforme dá a volta, como x.
                    if cams > 1 {
                        if cz > 0 || amb.envolve_x {
                            fluxo +=
                                temp[(cz + cams - 1) % cams * plano + c - cz * plano] - temp[c];
                        }
                        if cz + 1 < cams || amb.envolve_x {
                            fluxo += temp[(cz + 1) % cams * plano + c - cz * plano] - temp[c];
                        }
                    }
                    e[c] = temp[c] + cfg.difusao * fluxo;
                }
            }
        }
    }
    let manter = 1.0 - cfg.dissipacao;
    for v in e.iter_mut() {
        *v = (*v * manter).clamp(0.0, cfg.maximo);
    }
    raio
}
