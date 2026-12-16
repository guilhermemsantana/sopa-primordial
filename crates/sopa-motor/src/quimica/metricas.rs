//! Métricas da química para o painel (contagens por espécie, grupo e zona).

use serde::{Deserialize, Serialize};

use super::MORTO;
use crate::mundo::Mundo;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Metricas {
    pub tick: u64,
    /// Partículas vivas.
    pub vivas: u32,
    /// Por espécie (índice = tipo).
    pub contagem: Vec<u32>,
    /// `por_zona[zona][grupo]`, zonas na ordem de `config::ZONAS`.
    pub por_zona: Vec<Vec<u32>>,
    /// Maior molécula presente (Da), para acompanhar a complexidade.
    pub maior_massa: f32,
    /// Quantas vezes cada reação aconteceu desde o início.
    pub reacoes: Vec<u64>,
    /// Massa das partículas + implícita − (inicial + injetada − escapada).
    /// Fica perto de zero (só arredondamento): a massa se conserva.
    pub erro_massa: f64,
    pub energia_total: f64,
}

pub fn calcular(m: &Mundo) -> Option<Metricas> {
    let q = m.quimica.as_ref()?;
    let tab = &q.tab;
    let mut contagem = vec![0u32; tab.n];
    let mut por_zona = vec![vec![0u32; tab.grupos.len()]; super::config::ZONAS.len()];
    let mut maior: f32 = 0.0;
    let mut vivas = 0u32;
    for i in 0..m.p.len() {
        let t = m.p.tipo[i];
        if t == MORTO {
            continue;
        }
        vivas += 1;
        contagem[t as usize] += 1;
        let z = q.amb.zona[q.amb.celula(m.p.x[i], m.p.y[i])];
        por_zona[z as usize][tab.grupo[t as usize] as usize] += 1;
        maior = maior.max(tab.massa[t as usize]);
    }
    let b = &q.estado.balanco;
    let erro_massa = q.massa_particulas(&m.p) + b.massa_implicita
        - (b.massa_inicial + b.massa_injetada - b.massa_escapada);
    Some(Metricas {
        tick: m.tick,
        vivas,
        contagem,
        por_zona,
        maior_massa: maior,
        reacoes: q.estado.contagem_reacoes.clone(),
        erro_massa,
        energia_total: q.energia.iter().map(|&e| e as f64).sum(),
    })
}
