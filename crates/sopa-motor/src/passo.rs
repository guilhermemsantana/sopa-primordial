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
use crate::regras::{Interacao, Regras};
use crate::rng;

/// Cópia das colunas usadas no cálculo de forças, em ordem de célula do grid.
#[derive(Clone, Debug, Default)]
pub struct Ordenado {
    pub x: Vec<f32>,
    pub y: Vec<f32>,
    pub tipo: Vec<u8>,
    pub fx: Vec<f32>,
    pub fy: Vec<f32>,
}

impl Ordenado {
    fn reunir(&mut self, grid: &Grid, p: &Particulas) {
        self.x.clear();
        self.y.clear();
        self.tipo.clear();
        for &i in &grid.indices {
            let i = i as usize;
            self.x.push(p.x[i]);
            self.y.push(p.y[i]);
            self.tipo.push(p.tipo[i]);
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
}

/// Matriz de interação achatada (uma alocação contígua) para o laço quente.
struct TabelaInteracao {
    n: usize,
    dados: Vec<Par>,
}

impl TabelaInteracao {
    fn nova(r: &Regras) -> Self {
        let n = r.num_tipos as usize;
        let dados = r
            .matriz
            .iter()
            .flatten()
            .map(|i: &Interacao| Par {
                forca: i.forca,
                raio: i.raio,
                raio2: i.raio * i.raio,
                inv_raio: 1.0 / i.raio,
            })
            .collect();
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
    let n = m.p.len();
    let espaco = m.espaco();
    let raio_max = m.regras.raio_maximo();

    // 1. Grid espacial.
    m.grid.reconstruir(&espaco, raio_max, &m.p.x, &m.p.y);

    // 2. Forças: cada partícula calcula só a sua.
    //
    // Desempenho: copiamos posição e tipo para vetores ordenados por célula
    // (`ord`), então os vizinhos de uma célula ficam contíguos na memória.
    // A ordem de soma continua (célula vizinha, índice), a mesma de antes:
    // o resultado é idêntico bit a bit, só mais rápido.
    m.fx.resize(n, 0.0);
    m.fy.resize(n, 0.0);
    {
        let grid = &m.grid;
        let ord = &mut m.ordenado;
        ord.reunir(grid, &m.p);
        let (ox, oy, ot) = (&ord.x, &ord.y, &ord.tipo);
        let tabela = TabelaInteracao::nova(&m.regras);
        let nucleo = m.regras.fisica.raio_nucleo;
        ord.fx.resize(n, 0.0);
        ord.fy.resize(n, 0.0);
        ord.fx
            .par_iter_mut()
            .zip(ord.fy.par_iter_mut())
            .enumerate()
            .for_each(|(k, (fx_k, fy_k))| {
                let (xi, yi, ti) = (ox[k], oy[k], ot[k]);
                let linha = tabela.linha(ti);
                let (mut fx, mut fy) = (0.0f32, 0.0f32);
                for &c in grid.vizinhas(grid.celula_ordenada(k)) {
                    let faixa = grid.faixa(c);
                    for j in faixa {
                        if j == k {
                            continue;
                        }
                        let (dx, dy) = espaco.vetor(xi, yi, ox[j], oy[j]);
                        let d2 = dx * dx + dy * dy;
                        let par = &linha[ot[j] as usize];
                        if d2 >= par.raio2 || d2 == 0.0 {
                            continue;
                        }
                        let d = d2.sqrt();
                        // f / d numa divisão só: força ao longo de (dx, dy).
                        let f = curva(d * par.inv_raio, par.forca, nucleo) * par.raio / d;
                        fx += dx * f;
                        fy += dy * f;
                    }
                }
                *fx_k = fx;
                *fy_k = fy;
            });
        // Devolve as forças para a ordem de id.
        for (k, &i) in grid.indices.iter().enumerate() {
            m.fx[i as usize] = ord.fx[k];
            m.fy[i as usize] = ord.fy[k];
        }
    }

    // 3. Integração (Euler semi-implícito) + ruído browniano + bordas.
    let fis = &m.regras.fisica;
    let dt = fis.dt;
    let atrito = libm::powf(0.5, dt / fis.meia_vida_atrito);
    let fator = fis.fator_forca;
    let amplitude = fis.temperatura * dt.sqrt();
    let semente = m.config.semente;
    let tick = m.tick;
    let (largura, altura) = (espaco.largura, espaco.altura);
    let fx = &m.fx;
    let fy = &m.fy;
    let p = &mut m.p;
    (
        p.x.par_iter_mut(),
        p.y.par_iter_mut(),
        p.vx.par_iter_mut(),
        p.vy.par_iter_mut(),
        p.idade.par_iter_mut(),
        p.id.par_iter(),
        p.massa.par_iter(),
        fx.par_iter(),
        fy.par_iter(),
    )
        .into_par_iter()
        .for_each(|(x, y, vx, vy, idade, &id, &massa, &fx, &fy)| {
            let inv_m = 1.0 / massa;
            let mut nvx = *vx * atrito + fx * fator * inv_m * dt;
            let mut nvy = *vy * atrito + fy * fator * inv_m * dt;
            if amplitude > 0.0 {
                let (gx, gy) =
                    rng::gaussianas(rng::contador(semente, tick, id, rng::canal::BROWNIANO));
                nvx += amplitude * gx * inv_m;
                nvy += amplitude * gy * inv_m;
            }
            let (px, nvx) = espaco.aplicar_borda(*x + nvx * dt, nvx, largura);
            let (py, nvy) = espaco.aplicar_borda(*y + nvy * dt, nvy, altura);
            *x = px;
            *y = py;
            *vx = nvx;
            *vy = nvy;
            *idade = idade.saturating_add(1);
        });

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
        .map(|i| 0.5 * p.massa[i] * (p.vx[i] * p.vx[i] + p.vy[i] * p.vy[i]))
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
