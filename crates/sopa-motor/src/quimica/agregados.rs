//! Agregados de lipídios (micelas, bicamadas) e estatísticas de cadeias.
//!
//! Um agregado é um grupo de caudas hidrofóbicas encostadas umas nas outras
//! (componente conexa, distância < 1,5x a soma dos raios). É só medição: não
//! muda a simulação.

use serde::{Deserialize, Serialize};

use super::MORTO;
use super::ligacoes::{self, NENHUMA};
use crate::mundo::Mundo;

/// Mínimo de lipídios para contar como agregado.
pub const MINIMO: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Agregados {
    /// Lipídios (moléculas com cabeça polar e cauda hidrofóbica).
    pub lipidios: u32,
    /// Agregados com pelo menos [`MINIMO`] lipídios.
    pub agregados: u32,
    /// Lipídios no maior agregado.
    pub maior: u32,
    pub fracao_agregada: f32,
    /// Distância média das cabeças ao centro do agregado dividida pela das
    /// caudas (> 1: caudas por dentro, cabeças para fora).
    pub razao_cabeca_cauda: f32,
}

fn raiz(pai: &mut [u32], mut i: u32) -> u32 {
    while pai[i as usize] != i {
        pai[i as usize] = pai[pai[i as usize] as usize];
        i = pai[i as usize];
    }
    i
}

pub fn calcular(m: &Mundo) -> Agregados {
    let Some(q) = m.quimica.as_ref() else {
        return Agregados::default();
    };
    let p = &m.p;
    let hidro: Vec<f32> = q
        .config()
        .especies
        .iter()
        .map(|e| e.hidrofobicidade)
        .collect();
    let n = p.len();
    let ligada = |i: usize| i < q.lig.len() && ligacoes::quantas(q.lig[i]) > 0;
    // Caudas: contas hidrofóbicas ligadas. Cabeças: polares ligadas a uma cauda.
    let cauda: Vec<bool> = (0..n)
        .map(|i| p.tipo[i] != MORTO && ligada(i) && hidro[p.tipo[i] as usize] > 0.5)
        .collect();
    let cabeca: Vec<usize> = (0..n)
        .filter(|&i| {
            p.tipo[i] != MORTO
                && ligada(i)
                && hidro[p.tipo[i] as usize] < 0.0
                && q.lig[i].iter().any(|&j| j != NENHUMA && cauda[j as usize])
        })
        .collect();
    let mut a = Agregados {
        lipidios: cabeca.len() as u32,
        ..Default::default()
    };
    if cabeca.is_empty() {
        return a;
    }
    // Grade simples para achar caudas vizinhas.
    let esp = m.espaco();
    let rmax = q.tab.raio.iter().copied().fold(0.0f32, f32::max);
    let lado = 3.0 * rmax;
    let (cw, ch, cd) = (
        ((esp.largura / lado) as usize).max(1),
        ((esp.altura / lado) as usize).max(1),
        if esp.tres_d() {
            ((esp.profundidade / lado) as usize).max(1)
        } else {
            1
        },
    );
    let celula = |i: usize| {
        let cx = ((p.x[i] / esp.largura * cw as f32) as usize).min(cw - 1);
        let cy = ((p.y[i] / esp.altura * ch as f32) as usize).min(ch - 1);
        let cz = if cd > 1 {
            ((p.z[i] / esp.profundidade * cd as f32) as usize).min(cd - 1)
        } else {
            0
        };
        (cx, cy, cz)
    };
    let mut baldes: Vec<Vec<u32>> = vec![Vec::new(); cw * ch * cd];
    for (i, _) in cauda.iter().enumerate().filter(|(_, c)| **c) {
        let (cx, cy, cz) = celula(i);
        baldes[(cz * ch + cy) * cw + cx].push(i as u32);
    }
    let kz = if cd > 1 { 1i32 } else { 0 };
    let mut pai: Vec<u32> = (0..n as u32).collect();
    for i in 0..n {
        if !cauda[i] {
            continue;
        }
        let (cx, cy, cz) = celula(i);
        let ri = q.tab.raio[p.tipo[i] as usize];
        let mut vistos: Vec<usize> = Vec::with_capacity(27);
        for dz in -kz..=kz {
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let (nx, ny, nz) = (cx as i32 + dx, cy as i32 + dy, cz as i32 + dz);
                    let (nx, ny, nz) = (
                        nx.rem_euclid(cw as i32) as usize,
                        ny.rem_euclid(ch as i32) as usize,
                        nz.rem_euclid(cd as i32) as usize,
                    );
                    let b = (nz * ch + ny) * cw + nx;
                    // Grades pequenas repetem células ao dar a volta.
                    if vistos.contains(&b) {
                        continue;
                    }
                    vistos.push(b);
                    for &j in &baldes[b] {
                        let j = j as usize;
                        if j <= i {
                            continue;
                        }
                        let rj = q.tab.raio[p.tipo[j] as usize];
                        let [vx, vy, vz] =
                            esp.vetor3([p.x[i], p.y[i], p.z[i]], [p.x[j], p.y[j], p.z[j]]);
                        let lim = 1.5 * (ri + rj);
                        if vx * vx + vy * vy + vz * vz < lim * lim {
                            let (a, b) = (raiz(&mut pai, i as u32), raiz(&mut pai, j as u32));
                            if a != b {
                                pai[a.max(b) as usize] = a.min(b);
                            }
                        }
                    }
                }
            }
        }
        // A cauda também se une às outras contas de cauda da mesma molécula.
        for &j in &q.lig[i] {
            if j != NENHUMA && cauda[j as usize] {
                let (a, b) = (raiz(&mut pai, i as u32), raiz(&mut pai, j));
                if a != b {
                    pai[a.max(b) as usize] = a.min(b);
                }
            }
        }
    }
    // Lipídios por agregado (pela cauda ligada à cabeça).
    let mut tamanho = vec![0u32; n];
    let grupo_de: Vec<u32> = cabeca
        .iter()
        .map(|&h| {
            let t = q.lig[h]
                .iter()
                .copied()
                .find(|&j| j != NENHUMA && cauda[j as usize])
                .expect("cabeça com cauda");
            raiz(&mut pai, t)
        })
        .collect();
    for &g in &grupo_de {
        tamanho[g as usize] += 1;
    }
    let mut agregados = 0;
    let mut maior = 0;
    let mut agregada = 0;
    for &t in &tamanho {
        if t as usize >= MINIMO {
            agregados += 1;
            agregada += t;
        }
        maior = maior.max(t);
    }
    a.agregados = agregados;
    a.maior = maior;
    a.fracao_agregada = agregada as f32 / cabeca.len() as f32;

    // Cabeças vs. caudas: distância ao centro de cada agregado grande.
    let mut soma_cab = 0.0f64;
    let mut soma_cau = 0.0f64;
    let mut membros: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, &h) in cabeca.iter().enumerate() {
        let g = grupo_de[k] as usize;
        if tamanho[g] as usize >= 2 * MINIMO {
            membros[g].push(h);
        }
    }
    for lista in membros.iter().filter(|l| !l.is_empty()) {
        let base = lista[0];
        let b = [p.x[base], p.y[base], p.z[base]];
        // Centro em coordenadas relativas à primeira cabeça (vale no toro).
        let mut cab = Vec::new();
        let mut cau = Vec::new();
        for &h in lista {
            for k in ligacoes::molecula(&q.lig, h) {
                let v = esp.vetor3(b, [p.x[k], p.y[k], p.z[k]]);
                if k == h {
                    cab.push(v);
                } else if cauda[k] {
                    cau.push(v);
                }
            }
        }
        let todos = cab.len() + cau.len();
        let centro =
            |e: usize| cab.iter().chain(&cau).map(|v| v[e] as f64).sum::<f64>() / todos as f64;
        let (cx, cy, cz) = (centro(0), centro(1), centro(2));
        let dist = |v: &[f32; 3]| {
            ((v[0] as f64 - cx).powi(2) + (v[1] as f64 - cy).powi(2) + (v[2] as f64 - cz).powi(2))
                .sqrt()
        };
        soma_cab += cab.iter().map(dist).sum::<f64>() / cab.len() as f64;
        soma_cau += cau.iter().map(dist).sum::<f64>() / cau.len().max(1) as f64;
    }
    a.razao_cabeca_cauda = if soma_cau > 0.0 {
        (soma_cab / soma_cau) as f32
    } else {
        0.0
    };
    a
}

/// Comprimento (em monômeros) das cadeias de um conjunto de espécies.
/// Devolve, por cadeia com 2+ elos, (comprimento, índice da primeira partícula).
pub fn cadeias(m: &Mundo, especies: &[bool]) -> Vec<(u32, usize)> {
    let Some(q) = m.quimica.as_ref() else {
        return Vec::new();
    };
    let p = &m.p;
    let mut out = Vec::new();
    for i in 0..p.len().min(q.lig.len()) {
        let t = p.tipo[i];
        if t == MORTO || !especies[t as usize] {
            continue;
        }
        let l = q.lig[i];
        let n = ligacoes::quantas(l);
        // Começa só pelas pontas (uma ligação), e só pela de menor índice.
        if n != 1 {
            continue;
        }
        let cadeia = ligacoes::molecula(&q.lig, i);
        if cadeia[0] != i {
            continue;
        }
        out.push((cadeia.len() as u32, i));
    }
    out
}
