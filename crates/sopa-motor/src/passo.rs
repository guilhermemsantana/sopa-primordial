//! Um tick da simulação.
//!
//! ## Regras de determinismo seguidas aqui
//!
//! 1. Cada partícula acumula só a própria força, percorrendo os vizinhos em ordem
//!    fixa (célula vizinha em ordem crescente, índice crescente dentro da célula).
//!    Não há soma de floats entre threads.
//! 2. Ruído vem de um gerador por contador: função pura de (semente, tick, id, canal).
//! 3. Somas globais usam blocos de tamanho fixo ([`TAM_BLOCO`]), somados em ordem.
//! 4. Funções transcendentais via `libm` (Rust puro); nada de `mul_add`/fast-math.
//! 5. Nenhum `HashMap`/`HashSet` (bloqueado pelo `clippy.toml` do crate).

use rayon::prelude::*;

use crate::grid::Grid;
use crate::mundo::{Mundo, Particulas};
use crate::quimica::ambiente::{ARGILA, POCA};
use crate::quimica::config::Fase;
use crate::quimica::ligacoes::{self, NENHUMA};
use crate::quimica::{MORTO, Quimica};
use crate::regras::Regras;
use crate::rng;

/// Cópia das colunas usadas no cálculo de forças, em ordem de célula do grid.
#[derive(Clone, Debug, Default)]
pub struct Ordenado {
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub z: Vec<f32>,
    pub tipo: Vec<u8>,
    pub id: Vec<u32>,
    pub fx: Vec<f32>,
    pub fy: Vec<f32>,
    pub fz: Vec<f32>,
    /// Quantas ligações covalentes cada partícula tem (modo química).
    pub nlig: Vec<u8>,
    /// Parceiro de reação escolhido (índice no vetor de partículas) e reação.
    pub cand_j: Vec<u32>,
    pub cand_r: Vec<u16>,
}

impl Ordenado {
    fn reunir(&mut self, grid: &Grid, p: &Particulas) {
        self.x.clear();
        self.y.clear();
        self.z.clear();
        self.tipo.clear();
        self.id.clear();
        for &i in &grid.indices {
            let i = i as usize;
            self.x.push(p.x[i]);
            self.y.push(p.y[i]);
            self.z.push(p.z[i]);
            self.tipo.push(p.tipo[i]);
            self.id.push(p.id[i]);
        }
    }
}

/// Parâmetros de um par de tipos, pré-calculados para o laço quente.
#[derive(Clone, Copy)]
struct Par {
    forca: f32,
    raio: f32,
    raio2: f32,
    inv_raio: f32,
    /// Distância² de contato para reagir (0 = o par não reage).
    contato2: f32,
}

/// Matriz de interação achatada (uma alocação contígua) para o laço quente.
struct TabelaInteracao {
    n: usize,
    dados: Vec<Par>,
}

impl TabelaInteracao {
    fn nova(r: &Regras, q: Option<&Quimica>) -> Self {
        let n = r.num_tipos as usize;
        let mut dados = Vec::with_capacity(n * n);
        for (a, linha) in r.matriz.iter().enumerate() {
            for (b, i) in linha.iter().enumerate() {
                let contato2 = match q {
                    Some(q) if q.tab.tem_par(a as u8, b as u8) => {
                        let d = (q.tab.raio[a] + q.tab.raio[b]) * q.config().forcas.fator_contato;
                        (d * d).min(i.raio * i.raio)
                    }
                    _ => 0.0,
                };
                dados.push(Par {
                    forca: i.forca,
                    raio: i.raio,
                    raio2: i.raio * i.raio,
                    inv_raio: 1.0 / i.raio,
                    contato2,
                });
            }
        }
        Self { n, dados }
    }

    #[inline(always)]
    fn linha(&self, a: u8) -> &[Par] {
        let a = a as usize;
        &self.dados[a * self.n..(a + 1) * self.n]
    }
}

/// Tamanho fixo dos blocos de redução (independe do número de threads).
pub const TAM_BLOCO: usize = 4096;

/// Curva de força no estilo Particle Life.
///
/// `q` = distância / raio (0..1). Abaixo de `nucleo`, repulsão universal que
/// impede sobreposição; entre `nucleo` e 1, um "triângulo" com pico `forca`.
#[inline(always)]
pub fn curva(q: f32, forca: f32, nucleo: f32) -> f32 {
    if q < nucleo {
        q / nucleo - 1.0
    } else if q < 1.0 {
        forca * (1.0 - (2.0 * q - 1.0 - nucleo).abs() / (1.0 - nucleo))
    } else {
        0.0
    }
}

pub fn passo(m: &mut Mundo) {
    let mut quimica = m.quimica.take();
    let semente = m.config.semente;
    let tick = m.tick;
    if let Some(q) = quimica.as_deref_mut() {
        q.antes(&m.p, semente, tick);
    }
    let q = quimica.as_deref();

    let n = m.p.len();
    let espaco = m.espaco();
    let raio_max = m.regras.raio_maximo();

    // 1. Grid espacial (partículas mortas ficam de fora).
    m.grid
        .reconstruir(&espaco, raio_max, &m.p.x, &m.p.y, &m.p.z, &m.p.tipo);

    // 2. Forças: cada partícula calcula só a sua.
    //
    // Desempenho: copiamos posição e tipo para vetores ordenados por célula
    // (`ord`), então os vizinhos de uma célula ficam contíguos na memória.
    //
    // No modo química, o mesmo laço escolhe o parceiro de reação: entre os
    // pares em contato que passaram no sorteio, o de menor sorteio.
    m.fx.clear();
    m.fx.resize(n, 0.0);
    m.fy.clear();
    m.fy.resize(n, 0.0);
    m.fz.clear();
    m.fz.resize(n, 0.0);
    {
        let grid = &m.grid;
        let ord = &mut m.ordenado;
        ord.reunir(grid, &m.p);
        let vivas = grid.indices.len();
        ord.nlig.clear();
        if let Some(q) = q {
            ord.nlig.extend(
                grid.indices
                    .iter()
                    .map(|&i| ligacoes::quantas(q.lig[i as usize])),
            );
        }
        let (ox, oy, oz, ot, oid, onl) = (&ord.x, &ord.y, &ord.z, &ord.tipo, &ord.id, &ord.nlig);
        let (px, py, pz, pt) = (&m.p.x, &m.p.y, &m.p.z, &m.p.tipo);
        let tabela = TabelaInteracao::nova(&m.regras, q);
        let nucleo = m.regras.fisica.raio_nucleo;
        let indices = &grid.indices;
        ord.fx.resize(vivas, 0.0);
        ord.fy.resize(vivas, 0.0);
        ord.fz.resize(vivas, 0.0);
        ord.cand_j.clear();
        ord.cand_j.resize(vivas, u32::MAX);
        ord.cand_r.clear();
        ord.cand_r.resize(vivas, 0);
        (
            ord.fx.par_iter_mut(),
            ord.fy.par_iter_mut(),
            ord.fz.par_iter_mut(),
            ord.cand_j.par_iter_mut(),
            ord.cand_r.par_iter_mut(),
        )
            .into_par_iter()
            .enumerate()
            .for_each(|(k, (fx_k, fy_k, fz_k, cj_k, cr_k))| {
                let (xi, yi, zi, ti, idi) = (ox[k], oy[k], oz[k], ot[k], oid[k]);
                let i_orig = indices[k] as usize;
                // Ligações desta partícula e se ela ainda tem vaga para outra.
                let (lig_i, nl_i, vaga_i, par_i) = match q {
                    Some(q) => (
                        q.lig[i_orig],
                        onl[k],
                        onl[k] < q.tab.valencia[ti as usize],
                        q.par[i_orig],
                    ),
                    None => ([NENHUMA; 2], 0, false, NENHUMA),
                };
                let linha = tabela.linha(ti);
                let (mut fx, mut fy, mut fz) = (0.0f32, 0.0f32, 0.0f32);
                let mut melhor_u = f32::INFINITY;
                let mut melhor_id = u32::MAX;
                for &c in grid.vizinhas(grid.celula_ordenada(k)) {
                    let faixa = grid.faixa(c);
                    for j in faixa {
                        if j == k {
                            continue;
                        }
                        let [dx, dy, dz] = espaco.vetor3([xi, yi, zi], [ox[j], oy[j], oz[j]]);
                        let d2 = dx * dx + dy * dy + dz * dz;
                        let par = &linha[ot[j] as usize];
                        if d2 >= par.raio2 || d2 == 0.0 {
                            continue;
                        }
                        if d2 < par.contato2
                            && let Some(q) = q
                        {
                            let idj = oid[j];
                            let u = rng::uniforme(rng::par(
                                semente,
                                tick,
                                idi,
                                idj,
                                rng::canal::REACAO_PAR,
                            ));
                            if u < melhor_u || (u == melhor_u && idj < melhor_id) {
                                // Probabilidade na célula da molécula de menor id:
                                // as duas pontas do par calculam o mesmo valor.
                                let (xl, yl, zl) = if idi < idj {
                                    (xi, yi, zi)
                                } else {
                                    (ox[j], oy[j], oz[j])
                                };
                                let cel = q.amb.celula(xl, yl, zl);
                                let nc = q.tab.num_celulas;
                                let nl_j = onl[j];
                                let par_j = q.par[indices[j] as usize];
                                let ligadas_ij =
                                    lig_i[0] == indices[j] || lig_i[1] == indices[j];
                                // Formar ligação: as duas com vaga, sem par e ainda
                                // não ligadas entre si. Parear: as duas
                                // sem par, ao menos uma numa cadeia. Outras
                                // reações: as duas soltas.
                                // (Pareadas a um molde, ligam pelo molde: ver
                                // `Quimica::ligar_por_molde`.)
                                let pode_ligar = vaga_i
                                    && nl_j < q.tab.valencia[ot[j] as usize]
                                    && !ligadas_ij
                                    && par_i == NENHUMA
                                    && par_j == NENHUMA;
                                let pode_parear = par_i == NENHUMA
                                    && par_j == NENHUMA
                                    && (nl_i > 0 || nl_j > 0)
                                    && !ligadas_ij;
                                let pode_reagir = nl_i == 0
                                    && nl_j == 0
                                    && par_i == NENHUMA
                                    && par_j == NENHUMA;
                                let mut acum = 0.0;
                                for &r in q.tab.do_par(ti, ot[j]) {
                                    let reacao = &q.tab.reacoes[r as usize];
                                    let ok = if reacao.pareia {
                                        pode_parear
                                    } else if q.tab.e_ligacao[r as usize] {
                                        pode_ligar
                                    } else {
                                        pode_reagir
                                    };
                                    if !ok {
                                        continue;
                                    }
                                    acum += q.tab.prob[r as usize * nc + cel];
                                    if u < acum {
                                        melhor_u = u;
                                        melhor_id = idj;
                                        *cj_k = indices[j];
                                        *cr_k = r;
                                        break;
                                    }
                                }
                            }
                        }
                        let d = d2.sqrt();
                        // f / d numa divisão só: força ao longo de (dx, dy).
                        let f = curva(d * par.inv_raio, par.forca, nucleo) * par.raio / d;
                        fx += dx * f;
                        fy += dy * f;
                        fz += dz * f;
                    }
                }
                // Ligações covalentes: mola até encostar e, se a vizinha for um
                // elo do meio com rigidez, empurrão para a cadeia ficar reta.
                if nl_i > 0
                    && let Some(q) = q
                {
                    let ri = q.tab.raio[ti as usize];
                    for &b in &lig_i {
                        if b == NENHUMA {
                            continue;
                        }
                        let b = b as usize;
                        let tb = pt[b];
                        let [dx, dy, dz] = espaco.vetor3([xi, yi, zi], [px[b], py[b], pz[b]]);
                        let d = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-3);
                        let rb = q.tab.raio[tb as usize];
                        let r0 = ri + rb;
                        let tipo = q.tab.ligacao(ti, tb).expect("ligação válida");
                        let f = q.tab.ligs[tipo].mola * (d - r0).clamp(-r0, 2.0 * r0) / d;
                        fx += dx * f;
                        fy += dy * f;
                        fz += dz * f;
                        let rig = q.tab.rigidez[tb as usize];
                        if rig > 0.0 {
                            for &c in &q.lig[b] {
                                if c == NENHUMA || c as usize == i_orig {
                                    continue;
                                }
                                let c = c as usize;
                                let [ex, ey, ez] =
                                    espaco.vetor3([xi, yi, zi], [px[c], py[c], pz[c]]);
                                let e = (ex * ex + ey * ey + ez * ez).sqrt().max(1e-3);
                                let alvo = ri + 2.0 * rb + q.tab.raio[pt[c] as usize];
                                if e < alvo {
                                    let f = -rig * (alvo - e) / e;
                                    fx += ex * f;
                                    fy += ey * f;
                                    fz += ez * f;
                                }
                            }
                        }
                    }
                }
                // Par de bases: mola fraca até as duas encostarem.
                if par_i != NENHUMA
                    && let Some(q) = q
                    && let Some(tp) = &q.tab.par
                {
                    let b = par_i as usize;
                    let [dx, dy, dz] = espaco.vetor3([xi, yi, zi], [px[b], py[b], pz[b]]);
                    let d = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-3);
                    let r0 = q.tab.raio[ti as usize] + q.tab.raio[pt[b] as usize];
                    let f = tp.mola * (d - r0).clamp(-r0, 2.0 * r0) / d;
                    fx += dx * f;
                    fy += dy * f;
                    fz += dz * f;
                }
                *fx_k = fx;
                *fy_k = fy;
                *fz_k = fz;
            });
        // Devolve as forças (e escolhas) para a ordem do vetor de partículas.
        for (k, &i) in grid.indices.iter().enumerate() {
            m.fx[i as usize] = ord.fx[k];
            m.fy[i as usize] = ord.fy[k];
            m.fz[i as usize] = ord.fz[k];
        }
        if let Some(qm) = quimica.as_deref_mut() {
            qm.cand_j.clear();
            qm.cand_j.resize(n, u32::MAX);
            qm.cand_r.clear();
            qm.cand_r.resize(n, 0);
            for (k, &i) in grid.indices.iter().enumerate() {
                qm.cand_j[i as usize] = ord.cand_j[k];
                qm.cand_r[i as usize] = ord.cand_r[k];
            }
        }
    }
    let q = quimica.as_deref();

    // 3. Integração (Euler semi-implícito) + ruído browniano + bordas.
    //
    // No modo química: o ruído cresce com a temperatura local (sqrt(T/T_ref)),
    // gases sobem na água (bolhas) e moléculas dissolvidas caem da atmosfera (chuva).
    let fis = &m.regras.fisica;
    let dt = fis.dt;
    let atrito = libm::powf(0.5, dt / fis.meia_vida_atrito);
    let fator = fis.fator_forca;
    let amplitude = fis.temperatura * dt.sqrt();
    let externo = q.map(|q| {
        let t_ref = q.config().fisica.temperatura_referencia;
        let ruido: Vec<f32> = q
            .amb
            .temperatura
            .iter()
            .map(|&t| (t / t_ref).sqrt())
            .collect();
        (q, ruido)
    });
    let tres_d = espaco.tres_d();
    let (fx, fy, fz) = (&m.fx, &m.fy, &m.fz);
    let p = &m.p;
    // Calcula o novo estado de cada partícula lendo só o estado antigo
    // (posição, velocidade); depois grava. Ordem de operações igual à do 2D.
    let novos: Vec<[f32; 6]> = (0..n)
        .into_par_iter()
        .map(|i| {
            let (x, y, z) = (p.x[i], p.y[i], p.z[i]);
            let (vx, vy, vz) = (p.vx[i], p.vy[i], p.vz[i]);
            let tipo = p.tipo[i];
            if tipo == MORTO {
                return [x, y, z, vx, vy, vz];
            }
            let id = p.id[i];
            let inv_m = 1.0 / p.massa[i];
            let mut amp = amplitude;
            let (mut fx, mut fy, mut fz) = (fx[i], fy[i], fz[i]);
            if let Some((q, ruido)) = &externo {
                let c = q.amb.celula(x, y, z);
                amp *= ruido[c];
                // Adsorção: presa ao mineral, a molécula perde mobilidade.
                let mob = q.tab.mobilidade[q.amb.zona[c] as usize * q.tab.n + tipo as usize];
                if mob < 1.0 {
                    amp *= mob;
                    fx *= mob;
                    fy *= mob;
                    fz *= mob;
                }
                // Em 3D, o que a argila adsorve assenta no fundo das poças e fica
                // preso à superfície do mineral: anda sobre um plano.
                let zona = q.amb.zona[c];
                if q.amb.forca_argila > 0.0
                    && (zona == ARGILA || zona == POCA)
                    && q.tab.mobilidade[ARGILA as usize * q.tab.n + tipo as usize] < 1.0
                {
                    fy -= q.amb.forca_argila * (y - q.amb.plano_argila);
                }
                let sup = q.amb.superficie;
                if sup > 0.0 {
                    let f = &q.config().forcas;
                    match q.tab.fase[tipo as usize] {
                        Fase::Gas if y > sup => fy -= f.empuxo_gas,
                        Fase::Dissolvido if y < sup => fy += f.chuva,
                        _ => {}
                    }
                }
            }
            let mut nvx = vx * atrito + fx * fator * inv_m * dt;
            let mut nvy = vy * atrito + fy * fator * inv_m * dt;
            let mut nvz = vz * atrito + fz * fator * inv_m * dt;
            if amp > 0.0 {
                let (gx, gy) =
                    rng::gaussianas(rng::contador(semente, tick, id, rng::canal::BROWNIANO));
                nvx += amp * gx * inv_m;
                nvy += amp * gy * inv_m;
                if tres_d {
                    let (gz, _) =
                        rng::gaussianas(rng::contador(semente, tick, id, rng::canal::BROWNIANO_Z));
                    nvz += amp * gz * inv_m;
                }
            }
            let (px, nvx) = espaco.borda_x(x + nvx * dt, nvx);
            let (py, nvy) = espaco.borda_y(y + nvy * dt, nvy);
            let (pz, nvz) = if tres_d {
                espaco.borda_z(z + nvz * dt, nvz)
            } else {
                (z, vz)
            };
            [px, py, pz, nvx, nvy, nvz]
        })
        .collect();
    let p = &mut m.p;
    for (i, v) in novos.iter().enumerate() {
        if p.tipo[i] == MORTO {
            continue;
        }
        p.x[i] = v[0];
        p.y[i] = v[1];
        p.z[i] = v[2];
        p.vx[i] = v[3];
        p.vy[i] = v[4];
        p.vz[i] = v[5];
        p.idade[i] = p.idade[i].saturating_add(1);
    }

    // 4. Reações, fontes e escapes (sequencial, em ordem de índice).
    if let Some(qm) = quimica.as_deref_mut()
        && qm.resolver(&mut m.p, &mut m.proximo_id, semente, tick)
    {
        m.epoca_layout = m.epoca_layout.wrapping_add(1);
    }
    m.quimica = quimica;
    m.tick += 1;
}

/// Soma determinística: blocos de tamanho fixo somados em paralelo, depois em ordem.
pub fn soma_deterministica(valores: &[f32]) -> f64 {
    let parciais: Vec<f64> = valores
        .par_chunks(TAM_BLOCO)
        .map(|bloco| bloco.iter().map(|&v| v as f64).sum::<f64>())
        .collect();
    parciais.iter().sum()
}

/// Energia cinética total (½ m v²), calculada de forma determinística.
pub fn energia_cinetica(m: &Mundo) -> f64 {
    let p = &m.p;
    let por_particula: Vec<f32> = (0..p.len())
        .into_par_iter()
        .map(|i| {
            if p.tipo[i] == MORTO {
                0.0
            } else {
                0.5 * p.massa[i] * (p.vx[i] * p.vx[i] + p.vy[i] * p.vy[i] + p.vz[i] * p.vz[i])
            }
        })
        .collect();
    soma_deterministica(&por_particula)
}

#[cfg(test)]
mod testes {
    use super::curva;

    #[test]
    fn curva_tem_nucleo_repulsivo() {
        assert!(curva(0.0, 1.0, 0.3) < 0.0);
        assert!(curva(0.65, 1.0, 0.3) > 0.99);
        assert_eq!(curva(1.0, 1.0, 0.3), 0.0);
        assert!(curva(0.65, -1.0, 0.3) < -0.99);
    }
}
