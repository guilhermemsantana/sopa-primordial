//! Grid espacial uniforme para busca de vizinhos.
//!
//! A cada tick, as partículas são distribuídas em células com counting sort
//! estável: dentro de cada célula, os índices ficam em ordem crescente. Isso
//! dá uma ordem de vizinhos fixa (célula, índice), essencial para o
//! determinismo das somas de força.

use crate::geometria::Espaco;
use crate::quimica::MORTO;
use crate::regras::Borda;

/// Quantas células cabem num raio de interação (2 = célula com meio raio).
const SUBDIVISAO: u32 = 2;

/// Grid uniforme. O tamanho da célula é pelo menos `raio / SUBDIVISAO`, então
/// basta olhar as células a até `SUBDIVISAO` de distância em cada eixo.
#[derive(Clone, Debug, Default)]
pub struct Grid {
    pub colunas: u32,
    pub linhas: u32,
    pub tam_x: f32,
    pub tam_y: f32,
    /// `inicio[c]..inicio[c + 1]` são as posições de `indices` da célula `c`.
    pub inicio: Vec<u32>,
    /// Índices de partículas ordenados por célula (e por índice dentro dela).
    pub indices: Vec<u32>,
    /// Célula de cada partícula.
    pub celula_de: Vec<u32>,
    /// Célula de cada posição da ordem por célula (`celula_ord[k]`).
    pub celula_ord: Vec<u32>,
    /// Células vizinhas (incluindo a própria), sem repetição, em ordem fixa.
    vizinhos: Vec<[u32; 25]>,
    num_vizinhos: Vec<u8>,
    chave: (u32, u32, Option<Borda>),
}

impl Grid {
    /// Reconstrói o grid para as posições atuais.
    /// Partículas com tipo [`MORTO`] ficam de fora.
    pub fn reconstruir(
        &mut self,
        espaco: &Espaco,
        raio_max: f32,
        xs: &[f32],
        ys: &[f32],
        tipos: &[u8],
    ) {
        // Células com metade do raio: olhamos 5x5 células (área 6,25 r²) em vez
        // de 3x3 com células do tamanho do raio (área 9 r²): ~30% menos pares testados.
        let raio = raio_max.max(1e-3) / SUBDIVISAO as f32;
        let colunas = ((espaco.largura / raio) as u32).max(1);
        let linhas = ((espaco.altura / raio) as u32).max(1);
        if self.chave != (colunas, linhas, Some(espaco.borda)) {
            self.colunas = colunas;
            self.linhas = linhas;
            self.tam_x = espaco.largura / colunas as f32;
            self.tam_y = espaco.altura / linhas as f32;
            self.calcular_vizinhos(espaco.borda);
            self.chave = (colunas, linhas, Some(espaco.borda));
        }

        let n = xs.len();
        let num_celulas = (colunas * linhas) as usize;
        self.celula_de.resize(n, 0);
        self.inicio.clear();
        self.inicio.resize(num_celulas + 1, 0);

        let (inv_x, inv_y) = (1.0 / self.tam_x, 1.0 / self.tam_y);
        let mut vivas = 0usize;
        for i in 0..n {
            if tipos[i] == MORTO {
                self.celula_de[i] = u32::MAX;
                continue;
            }
            vivas += 1;
            let cx = ((xs[i] * inv_x) as u32).min(colunas - 1);
            let cy = ((ys[i] * inv_y) as u32).min(linhas - 1);
            let c = cy * colunas + cx;
            self.celula_de[i] = c;
            self.inicio[c as usize + 1] += 1;
        }
        for c in 0..num_celulas {
            self.inicio[c + 1] += self.inicio[c];
        }
        // Counting sort estável: percorre os índices em ordem crescente.
        self.indices.resize(vivas, 0);
        let mut cursor: Vec<u32> = self.inicio[..num_celulas].to_vec();
        for i in 0..n {
            if self.celula_de[i] == u32::MAX {
                continue;
            }
            let c = self.celula_de[i] as usize;
            self.indices[cursor[c] as usize] = i as u32;
            cursor[c] += 1;
        }
        self.celula_ord.clear();
        self.celula_ord
            .extend(self.indices.iter().map(|&i| self.celula_de[i as usize]));
    }

    fn calcular_vizinhos(&mut self, borda: Borda) {
        let (cols, lins) = (self.colunas as i64, self.linhas as i64);
        let total = (cols * lins) as usize;
        self.vizinhos = vec![[0; 25]; total];
        self.num_vizinhos = vec![0; total];
        for cy in 0..lins {
            for cx in 0..cols {
                let c = (cy * cols + cx) as usize;
                let mut lista: Vec<u32> = Vec::with_capacity(25);
                let k = SUBDIVISAO as i64;
                for dy in -k..=k {
                    for dx in -k..=k {
                        let (mut nx, mut ny) = (cx + dx, cy + dy);
                        if borda.envolve_x() {
                            nx = nx.rem_euclid(cols);
                        } else if nx < 0 || nx >= cols {
                            continue;
                        }
                        if borda.envolve_y() {
                            ny = ny.rem_euclid(lins);
                        } else if ny < 0 || ny >= lins {
                            continue;
                        }
                        lista.push((ny * cols + nx) as u32);
                    }
                }
                // Grids pequenos (menos de 3 células) repetem vizinhos no toro.
                lista.sort_unstable();
                lista.dedup();
                self.num_vizinhos[c] = lista.len() as u8;
                self.vizinhos[c][..lista.len()].copy_from_slice(&lista);
            }
        }
    }

    /// Células vizinhas da célula `c` (incluindo ela mesma), em ordem crescente.
    #[inline(always)]
    pub fn vizinhas(&self, c: u32) -> &[u32] {
        let c = c as usize;
        &self.vizinhos[c][..self.num_vizinhos[c] as usize]
    }

    /// Posições (em `indices`, ou seja, na ordem por célula) da célula `c`.
    #[inline(always)]
    pub fn faixa(&self, c: u32) -> std::ops::Range<usize> {
        let c = c as usize;
        self.inicio[c] as usize..self.inicio[c + 1] as usize
    }

    /// Célula da partícula que está na posição `k` da ordem por célula.
    #[inline(always)]
    pub fn celula_ordenada(&self, k: usize) -> u32 {
        self.celula_ord[k]
    }

    /// Índices das partículas na célula `c`.
    #[inline(always)]
    pub fn na_celula(&self, c: u32) -> &[u32] {
        let c = c as usize;
        &self.indices[self.inicio[c] as usize..self.inicio[c + 1] as usize]
    }
}
