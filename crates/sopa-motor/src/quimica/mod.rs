//! Química prebiótica: espécies, ambiente, energia e reações.
//!
//! Cada partícula é uma molécula (ou um íon). Reações trocam a espécie das
//! partículas, juntam duas numa (a outra morre) ou quebram uma em várias.
//! A água é implícita: é o meio, e entra como "atividade da água" de cada zona.
//!
//! ## Determinismo das reações
//!
//! 1. Dentro do laço de forças (paralelo), cada molécula escolhe no máximo um
//!    parceiro: o par em contato com o menor sorteio `par(id_a, id_b)` que passou
//!    na probabilidade. O sorteio e a probabilidade são simétricos (usam a célula
//!    da molécula de menor id), então as duas pontas veem o mesmo número.
//! 2. Uma reação de par só acontece se a escolha for mútua.
//! 3. A aplicação é sequencial, em ordem de índice, e só ela mexe no campo de
//!    energia e cria ou mata partículas.

pub mod ambiente;
pub mod config;
pub mod energia;
pub mod metricas;
pub mod propriedades;
pub mod reacoes;

use serde::{Deserialize, Serialize};

pub use ambiente::Ambiente;
pub use config::{ConfigQuimica, ErroConfig};
pub use energia::Raio;
pub use reacoes::Tabelas;

use crate::mundo::Particulas;
use crate::rng;

/// Tipo de uma partícula morta (vaga reaproveitável até a próxima compactação).
pub const MORTO: u8 = 255;

/// Contabilidade de massa (Da) que entra e sai das partículas.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Balanco {
    /// Massa inicial das partículas.
    pub massa_inicial: f64,
    /// Entrou por fontes e intervenções.
    pub massa_injetada: f64,
    /// Saiu por escape (ex.: H2 para o espaço).
    pub massa_escapada: f64,
    /// Foi para subprodutos não simulados (água, H2, resíduos); negativa se
    /// mais água foi consumida do que liberada.
    pub massa_implicita: f64,
}

/// Parte da química que é estado (vai para o hash e para o snapshot).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EstadoQuimica {
    pub config: ConfigQuimica,
    pub balanco: Balanco,
    /// Quantas vezes cada reação aconteceu.
    pub contagem_reacoes: Vec<u64>,
    pub ultimo_raio: Option<Raio>,
}

#[derive(Clone, Debug)]
pub struct Quimica {
    pub estado: EstadoQuimica,
    /// Campo de energia livre (por célula do ambiente).
    pub energia: Vec<f32>,
    // Derivados da configuração.
    pub amb: Ambiente,
    pub tab: Tabelas,
    temp: Vec<f32>,
    /// Escolha de parceiro de cada partícula no tick (por índice).
    pub(crate) cand_j: Vec<u32>,
    pub(crate) cand_r: Vec<u16>,
    usado: Vec<bool>,
}

/// Nascimento pendente (aplicado no fim da resolução).
struct Nascimento {
    tipo: u8,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
}

impl Quimica {
    pub fn nova(estado: EstadoQuimica, energia: Vec<f32>) -> Self {
        let amb = Ambiente::novo(&estado.config);
        let tab = Tabelas::novas(&estado.config, &amb);
        let mut energia = energia;
        energia.resize(amb.num_celulas(), 0.0);
        Self {
            estado,
            energia,
            amb,
            tab,
            temp: Vec::new(),
            cand_j: Vec::new(),
            cand_r: Vec::new(),
            usado: Vec::new(),
        }
    }

    pub fn config(&self) -> &ConfigQuimica {
        &self.estado.config
    }

    /// Prepara o tick: água das poças, energia, catalisadores e probabilidades.
    pub(crate) fn antes(&mut self, p: &Particulas, semente: u64, tick: u64) {
        self.amb.atualizar(tick);
        let raio = energia::atualizar(
            &mut self.energia,
            &mut self.temp,
            &self.amb,
            &self.estado.config.energia,
            self.estado.config.mundo.largura,
            semente,
            tick,
        );
        if raio.is_some() {
            self.estado.ultimo_raio = raio;
        }
        self.tab
            .contar_catalisadores(&self.amb, &p.tipo, &p.x, &p.y);
        self.tab.atualizar_probabilidades(&self.amb, &self.energia);
    }

    /// Aplica as reações escolhidas, fontes e escapes. Devolve se o layout mudou
    /// (partículas compactadas).
    pub(crate) fn resolver(
        &mut self,
        p: &mut Particulas,
        proximo_id: &mut u32,
        semente: u64,
        tick: u64,
    ) -> bool {
        let n = p.len();
        self.usado.clear();
        self.usado.resize(n, false);
        let mut nascimentos: Vec<Nascimento> = Vec::new();
        let mut mortos = 0usize;
        let nc = self.tab.num_celulas;
        for i in 0..n {
            let ti = p.tipo[i];
            if ti == MORTO {
                mortos += 1;
                continue;
            }
            if self.usado[i] {
                continue;
            }
            // Escape pelo topo (ex.: H2 perdido para o espaço).
            let (faixa, pe) = self.tab.escape[ti as usize];
            if pe > 0.0
                && p.y[i] < faixa
                && rng::uniforme(rng::contador(semente, tick, p.id[i], rng::canal::FONTES)) < pe
            {
                self.estado.balanco.massa_escapada += self.tab.massa[ti as usize] as f64;
                p.tipo[i] = MORTO;
                mortos += 1;
                continue;
            }
            // Reação de par (escolha mútua).
            let j = self.cand_j[i];
            if j != u32::MAX {
                let j = j as usize;
                if self.cand_j[j] == i as u32 && !self.usado[j] && p.tipo[j] != MORTO {
                    let r = self.cand_r[i] as usize;
                    if self.aplicar(r, i, Some(j), p, &mut nascimentos, semente, tick) {
                        self.usado[i] = true;
                        self.usado[j] = true;
                        continue;
                    }
                }
            }
            // Reação de uma molécula só (decomposição, fotólise, hidrólise).
            let lista = &self.tab.uni[ti as usize];
            if !lista.is_empty() {
                let c = self.amb.celula(p.x[i], p.y[i]);
                let u = rng::uniforme(rng::contador(
                    semente,
                    tick,
                    p.id[i],
                    rng::canal::REACAO_UNI,
                ));
                let mut acum = 0.0;
                let mut escolhida = None;
                for &r in lista {
                    acum += self.tab.prob[r as usize * nc + c];
                    if u < acum {
                        escolhida = Some(r as usize);
                        break;
                    }
                }
                if let Some(r) = escolhida
                    && self.aplicar(r, i, None, p, &mut nascimentos, semente, tick)
                {
                    self.usado[i] = true;
                }
            }
        }
        let _ = mortos;
        let mortos = p.tipo.iter().filter(|&&t| t == MORTO).count();

        self.injetar_fontes(&mut nascimentos, p, semente, tick, mortos);

        // Nascimentos ocupam vagas de mortos (em ordem de índice) ou vão para o fim.
        let mut cursor = 0usize;
        for b in nascimentos {
            while cursor < p.len() && p.tipo[cursor] != MORTO {
                cursor += 1;
            }
            let id = *proximo_id;
            *proximo_id += 1;
            let inercia = self.tab.inercia[b.tipo as usize];
            if cursor < p.len() {
                p.id[cursor] = id;
                p.tipo[cursor] = b.tipo;
                p.x[cursor] = b.x;
                p.y[cursor] = b.y;
                p.vx[cursor] = b.vx;
                p.vy[cursor] = b.vy;
                p.massa[cursor] = inercia;
                p.energia[cursor] = 1.0;
                p.idade[cursor] = 0;
                cursor += 1;
            } else {
                p.id.push(id);
                p.tipo.push(b.tipo);
                p.x.push(b.x);
                p.y.push(b.y);
                p.vx.push(b.vx);
                p.vy.push(b.vy);
                p.massa.push(inercia);
                p.energia.push(1.0);
                p.idade.push(0);
            }
        }

        // Compacta quando há muitas vagas.
        let mortos = p.tipo.iter().filter(|&&t| t == MORTO).count();
        if mortos > 256 && mortos * 10 > p.len() {
            compactar(p);
            true
        } else {
            false
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn aplicar(
        &mut self,
        r: usize,
        i: usize,
        j: Option<usize>,
        p: &mut Particulas,
        nascimentos: &mut Vec<Nascimento>,
        semente: u64,
        tick: u64,
    ) -> bool {
        let reacao = &self.tab.reacoes[r];
        let c = self.amb.celula(p.x[i], p.y[i]);
        let maximo = self.estado.config.energia.maximo;
        if reacao.delta_energia > 0.0 {
            if self.energia[c] < reacao.delta_energia {
                return false;
            }
            self.energia[c] -= reacao.delta_energia;
        } else {
            self.energia[c] = (self.energia[c] - reacao.delta_energia).min(maximo);
        }
        // Vagas dos reagentes, na ordem da reação.
        let vagas: Vec<usize> = match j {
            Some(j) if p.tipo[i] == reacao.a => vec![i, j],
            Some(j) => vec![j, i],
            None => vec![i],
        };
        // Velocidade do centro de massa (momento conservado).
        let (mut mx, mut my, mut mt) = (0.0f32, 0.0f32, 0.0f32);
        for &v in &vagas {
            let m = self.tab.massa[p.tipo[v] as usize];
            mx += m * p.vx[v];
            my += m * p.vy[v];
            mt += m;
        }
        let (vx, vy) = (mx / mt, my / mt);
        let base = vagas[0];
        let (bx, by) = (p.x[base], p.y[base]);
        let raio_base = self.tab.raio[p.tipo[base] as usize];
        for (k, &prod) in reacao.produtos.iter().enumerate() {
            if let Some(&v) = vagas.get(k) {
                p.tipo[v] = prod;
                p.massa[v] = self.tab.inercia[prod as usize];
                p.vx[v] = vx;
                p.vy[v] = vy;
                p.idade[v] = 0;
            } else {
                // Produto extra: nasce encostado na molécula base, em direção sorteada.
                let bits = rng::contador(
                    semente,
                    tick,
                    p.id[base] ^ (k as u32) << 24,
                    rng::canal::POSICAO,
                );
                let ang = core::f32::consts::TAU * rng::uniforme(bits);
                let d = raio_base + self.tab.raio[prod as usize];
                let largura = self.estado.config.mundo.largura;
                let altura = self.estado.config.mundo.altura;
                nascimentos.push(Nascimento {
                    tipo: prod,
                    x: (bx + d * libm::cosf(ang)).rem_euclid(largura),
                    y: (by + d * libm::sinf(ang)).clamp(0.0, altura),
                    vx,
                    vy,
                });
            }
        }
        for &v in vagas.iter().skip(reacao.produtos.len()) {
            p.tipo[v] = MORTO;
        }
        self.estado.balanco.massa_implicita += reacao.massa_implicita;
        self.estado.contagem_reacoes[r] += 1;
        true
    }

    fn injetar_fontes(
        &mut self,
        nascimentos: &mut Vec<Nascimento>,
        p: &Particulas,
        semente: u64,
        tick: u64,
        mortos: usize,
    ) {
        let cfg = &self.estado.config;
        let vivos = p.len() - mortos + nascimentos.len();
        if vivos >= cfg.mundo.max_particulas as usize {
            return;
        }
        for (k, inj) in cfg.injecoes.iter().enumerate() {
            let zona = ambiente::indice_zona(&inj.zona).expect("validado");
            let celulas: Vec<usize> = (0..self.amb.num_celulas())
                .filter(|&c| self.amb.zona[c] == zona)
                .collect();
            if celulas.is_empty() {
                continue;
            }
            let base = (k as u32) << 16;
            let inteiro = inj.taxa.floor();
            let frac = inj.taxa - inteiro;
            let mut quantas = inteiro as u32;
            if rng::uniforme(rng::contador(
                semente,
                tick,
                base,
                rng::canal::FONTES ^ 0xF0,
            )) < frac
            {
                quantas += 1;
            }
            let t = cfg.indice_especie(&inj.especie).expect("validado");
            for q in 0..quantas {
                let bits = rng::contador(semente, tick, base + 1 + q, rng::canal::FONTES ^ 0xF1);
                let c = celulas[((bits >> 32) as usize * celulas.len()) >> 32];
                let (cx, cy) = (c as u32 % self.amb.colunas, c as u32 / self.amb.colunas);
                let fx = rng::uniforme(bits);
                let fy = rng::uniforme(bits.rotate_left(24));
                nascimentos.push(Nascimento {
                    tipo: t,
                    x: (cx as f32 + fx) * self.amb.tam_x,
                    y: (cy as f32 + fy) * self.amb.tam_y,
                    vx: 0.0,
                    vy: 0.0,
                });
                self.estado.balanco.massa_injetada += self.tab.massa[t as usize] as f64;
            }
        }
    }

    /// Intervenção: coloca `quantidade` moléculas num disco (gravada na cadeia).
    #[allow(clippy::too_many_arguments)]
    pub fn injetar(
        &mut self,
        p: &mut Particulas,
        proximo_id: &mut u32,
        especie: u8,
        quantidade: u32,
        centro: (f32, f32),
        raio: f32,
        semente: u64,
        tick: u64,
    ) {
        let cfg = &self.estado.config;
        let (largura, altura) = (cfg.mundo.largura, cfg.mundo.altura);
        for q in 0..quantidade {
            let bits = rng::contador(semente, tick, q, rng::canal::POSICAO ^ 0x1717);
            let ang = core::f32::consts::TAU * rng::uniforme(bits);
            let d = raio * rng::uniforme(bits.rotate_left(24)).sqrt();
            let id = *proximo_id;
            *proximo_id += 1;
            p.id.push(id);
            p.tipo.push(especie);
            p.x.push((centro.0 + d * libm::cosf(ang)).rem_euclid(largura));
            p.y.push((centro.1 + d * libm::sinf(ang)).clamp(0.0, altura));
            p.vx.push(0.0);
            p.vy.push(0.0);
            p.massa.push(self.tab.inercia[especie as usize]);
            p.energia.push(1.0);
            p.idade.push(0);
            self.estado.balanco.massa_injetada += self.tab.massa[especie as usize] as f64;
        }
    }

    /// Massa (Da) somada das partículas vivas.
    pub fn massa_particulas(&self, p: &Particulas) -> f64 {
        p.tipo
            .iter()
            .filter(|&&t| t != MORTO)
            .map(|&t| self.tab.massa[t as usize] as f64)
            .sum()
    }
}

/// Remove as partículas mortas mantendo a ordem das vivas.
pub fn compactar(p: &mut Particulas) {
    let manter: Vec<bool> = p.tipo.iter().map(|&t| t != MORTO).collect();
    macro_rules! filtrar {
        ($($c:ident),*) => {$(
            let mut k = 0;
            p.$c.retain(|_| { let m = manter[k]; k += 1; m });
        )*};
    }
    filtrar!(id, tipo, x, y, vx, vy, massa, energia, idade);
}
