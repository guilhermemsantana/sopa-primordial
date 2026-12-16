//! Métricas da química para o painel (contagens por espécie, grupo e zona).

use serde::{Deserialize, Serialize};

use super::MORTO;
use super::agregados::{self, Agregados};
use crate::mundo::Mundo;

/// Cadeias com pelo menos este número de elos contam como "longas"
/// (o critério da transição para o mundo de RNA usa 8).
pub const LONGA: u32 = 8;

/// Cadeias de um tipo de polímero (RNA, peptídeo).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Polimero {
    /// Nome do tipo de ligação.
    pub nome: String,
    /// Cadeias com 2+ elos.
    pub cadeias: u32,
    /// Monômeros presos em cadeias.
    pub em_cadeias: u32,
    pub maior: u32,
    /// Cadeias com [`LONGA`]+ elos, por zona (pela primeira partícula).
    pub longas_por_zona: Vec<u32>,
    /// Quantas cadeias há de cada comprimento (índice = comprimento, até 32+).
    pub histograma: Vec<u32>,
}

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
    pub polimeros: Vec<Polimero>,
    pub lipidios: Agregados,
    /// Ligações formadas e quebradas desde o início, por tipo.
    pub ligacoes: Vec<[u64; 2]>,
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
        let z = q.amb.zona[q.amb.celula(m.p.x[i], m.p.y[i], m.p.z[i])];
        por_zona[z as usize][tab.grupo[t as usize] as usize] += 1;
        maior = maior.max(tab.massa[t as usize]);
    }
    let b = &q.estado.balanco;
    let erro_massa = q.massa_particulas(&m.p) + b.massa_implicita
        - (b.massa_inicial + b.massa_injetada - b.massa_escapada - b.massa_removida);
    let polimeros = q
        .config()
        .ligacoes
        .iter()
        .filter(|l| l.formacao.is_some())
        .map(|l| {
            let mascara: Vec<bool> = q
                .config()
                .especies
                .iter()
                .map(|e| l.especies.contains(&e.nome))
                .collect();
            let lista = agregados::cadeias(m, &mascara);
            let mut longas = vec![0u32; super::config::ZONAS.len()];
            let mut histograma = vec![0u32; 33];
            for &(n, i) in &lista {
                histograma[(n as usize).min(32)] += 1;
                if n >= LONGA {
                    let z = q.amb.zona[q.amb.celula(m.p.x[i], m.p.y[i], m.p.z[i])];
                    longas[z as usize] += 1;
                }
            }
            Polimero {
                nome: l.nome.clone(),
                cadeias: lista.len() as u32,
                em_cadeias: lista.iter().map(|c| c.0).sum(),
                maior: lista.iter().map(|c| c.0).max().unwrap_or(0),
                longas_por_zona: longas,
                histograma,
            }
        })
        .collect();
    Some(Metricas {
        tick: m.tick,
        vivas,
        contagem,
        por_zona,
        maior_massa: maior,
        reacoes: q.estado.contagem_reacoes.clone(),
        erro_massa,
        energia_total: q.energia.iter().map(|&e| e as f64).sum(),
        polimeros,
        lipidios: agregados::calcular(m),
        ligacoes: q.estado.contagem_ligacoes.clone(),
    })
}
