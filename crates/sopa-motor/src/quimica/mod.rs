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

pub mod agregados;
pub mod ambiente;
pub mod config;
pub mod energia;
pub mod ligacoes;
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
use ligacoes::NENHUMA;

/// Tipo de uma partícula morta (vaga reaproveitável até a próxima compactação).
pub const MORTO: u8 = 255;

fn e_zero(v: &f64) -> bool {
    *v == 0.0
}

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
    /// Saiu por sumidouros (adsorção, sedimentação).
    #[serde(default, skip_serializing_if = "e_zero")]
    pub massa_removida: f64,
}

/// Parte da química que é estado (vai para o hash e para o snapshot).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EstadoQuimica {
    pub config: ConfigQuimica,
    pub balanco: Balanco,
    /// Quantas vezes cada reação aconteceu.
    pub contagem_reacoes: Vec<u64>,
    /// Por tipo de ligação: [formadas, quebradas].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contagem_ligacoes: Vec<[u64; 2]>,
    pub ultimo_raio: Option<Raio>,
    /// Contagens do pareamento de bases (etapa 3).
    #[serde(default, skip_serializing_if = "ContagemPareamento::vazia")]
    pub pareamento: ContagemPareamento,
}

/// Quantos pares de bases se formaram e soltaram, e quantas ligações foram
/// guiadas por um molde (cópia).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ContagemPareamento {
    pub formados: u64,
    pub soltos: u64,
    pub ligacoes_molde: u64,
    /// Ligações por molde com o par certo (Watson–Crick) dos dois lados.
    #[serde(default)]
    pub ligacoes_molde_corretas: u64,
}

impl ContagemPareamento {
    fn vazia(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug)]
pub struct Quimica {
    pub estado: EstadoQuimica,
    /// Campo de energia livre (por célula do ambiente).
    pub energia: Vec<f32>,
    /// Ligações covalentes de cada partícula (mesmo índice de `Particulas`).
    pub lig: Vec<[u32; 2]>,
    /// Par de bases de cada partícula ([`NENHUMA`] = sem par).
    pub par: Vec<u32>,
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
    z: f32,
    vx: f32,
    vy: f32,
    vz: f32,
    /// Liga-se à partícula do nascimento anterior (contas de um composto).
    liga_anterior: bool,
}

/// Posições das contas de uma molécula em linha, a partir de `origem`, na
/// direção `dir` (unitária), cada uma encostada na anterior.
fn enfileirar(raio: &[f32], molde: &[u8], origem: [f32; 3], dir: [f32; 3]) -> Vec<[f32; 3]> {
    let mut d = 0.0;
    let mut out = Vec::with_capacity(molde.len());
    for (k, &t) in molde.iter().enumerate() {
        if k > 0 {
            d += raio[molde[k - 1] as usize] + raio[t as usize];
        }
        out.push([
            origem[0] + d * dir[0],
            origem[1] + d * dir[1],
            origem[2] + d * dir[2],
        ]);
    }
    out
}

impl Quimica {
    pub fn nova(estado: EstadoQuimica, energia: Vec<f32>, lig: Vec<[u32; 2]>) -> Self {
        let amb = Ambiente::novo(&estado.config);
        let tab = Tabelas::novas(&estado.config, &amb);
        let mut energia = energia;
        energia.resize(amb.num_celulas(), 0.0);
        let mut estado = estado;
        estado
            .contagem_ligacoes
            .resize(estado.config.ligacoes.len(), [0, 0]);
        Self {
            estado,
            energia,
            lig,
            par: Vec::new(),
            amb,
            tab,
            temp: Vec::new(),
            cand_j: Vec::new(),
            cand_r: Vec::new(),
            usado: Vec::new(),
        }
    }

    /// Garante as vagas fixas (5', 3') das cadeias dirigidas (ex.: cadeias de
    /// snapshots anteriores à etapa 3). Chamada por quem monta `lig`.
    pub fn normalizar_direcao_com(&mut self, tipo: &[u8]) {
        if !self.tab.ligs.iter().any(|l| l.dirigida) {
            return;
        }
        let tab = &self.tab;
        ligacoes::normalizar_dirigidas(&mut self.lig, |a, b| {
            a < tipo.len() && b < tipo.len() && tab.dirigida(tipo[a], tipo[b])
        });
    }

    pub fn config(&self) -> &ConfigQuimica {
        &self.estado.config
    }

    /// Prepara o tick: água das poças, energia, catalisadores e probabilidades.
    pub(crate) fn antes(&mut self, p: &Particulas, semente: u64, tick: u64) {
        self.lig.resize(p.len(), [NENHUMA; 2]);
        self.par.resize(p.len(), NENHUMA);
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
            .contar_catalisadores(&self.amb, &p.tipo, [&p.x, &p.y, &p.z]);
        self.tab.atualizar_probabilidades(&self.amb, &self.energia);
    }

    /// Aplica as reações escolhidas, ligações, sumidouros, fontes e escapes.
    /// Devolve se o layout mudou (partículas compactadas).
    pub(crate) fn resolver(
        &mut self,
        p: &mut Particulas,
        proximo_id: &mut u32,
        semente: u64,
        tick: u64,
    ) -> bool {
        let n = p.len();
        self.lig.resize(n, [NENHUMA; 2]);
        self.par.resize(n, NENHUMA);
        self.usado.clear();
        self.usado.resize(n, false);
        let mut nascimentos: Vec<Nascimento> = Vec::new();
        let nc = self.tab.num_celulas;
        for i in 0..n {
            let ti = p.tipo[i];
            if ti == MORTO || self.usado[i] {
                continue;
            }
            // Presa numa cadeia ou num par de bases: não reage como molécula solta.
            let ligada = ligacoes::quantas(self.lig[i]) > 0 || self.par[i] != NENHUMA;
            // Escape pelo topo (ex.: H2 perdido para o espaço).
            let (faixa, pe) = self.tab.escape[ti as usize];
            if pe > 0.0
                && !ligada
                && p.y[i] < faixa
                && rng::uniforme(rng::contador(semente, tick, p.id[i], rng::canal::FONTES)) < pe
            {
                self.estado.balanco.massa_escapada += self.tab.massa[ti as usize] as f64;
                p.tipo[i] = MORTO;
                continue;
            }
            // Sumidouro: a molécula inteira sai (adsorção, sedimentação).
            if !self.tab.sumidouro[ti as usize].is_empty() {
                let z = self.amb.zona[self.amb.celula(p.x[i], p.y[i], p.z[i])];
                let u = rng::uniforme(rng::contador(semente, tick, p.id[i], rng::canal::SUMIDOURO));
                let sai = self.tab.sumidouro[ti as usize]
                    .iter()
                    .any(|&(zs, prob)| zs == z && u < prob);
                if sai {
                    self.remover_molecula(p, i);
                    continue;
                }
            }
            // Reação de par (escolha mútua).
            let j = self.cand_j[i];
            if j != u32::MAX {
                let j = j as usize;
                if self.cand_j[j] == i as u32 && !self.usado[j] && p.tipo[j] != MORTO {
                    let r = self.cand_r[i] as usize;
                    let feita = if self.tab.reacoes[r].pareia {
                        self.formar_par(i, j)
                    } else if self.tab.reacoes[r].liga.is_some() {
                        self.formar_ligacao(r, i, j, p)
                    } else if !ligada
                        && ligacoes::quantas(self.lig[j]) == 0
                        && self.par[j] == NENHUMA
                    {
                        self.aplicar(r, i, Some(j), p, &mut nascimentos, semente, tick)
                    } else {
                        false
                    };
                    if feita {
                        self.usado[i] = true;
                        self.usado[j] = true;
                        continue;
                    }
                }
            }
            // Reação de uma molécula só (decomposição, fotólise, hidrólise).
            // Monômeros presos numa cadeia ficam protegidos.
            let lista = &self.tab.uni[ti as usize];
            if !lista.is_empty() && !ligada {
                let c = self.amb.celula(p.x[i], p.y[i], p.z[i]);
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

        self.ligar_por_molde(p, semente, tick);
        self.quebrar_ligacoes(p, semente, tick);
        self.soltar_pares(p, semente, tick);

        let mortos = p.tipo.iter().filter(|&&t| t == MORTO).count();
        self.injetar_fontes(&mut nascimentos, p, semente, tick, mortos);

        // Nascimentos ocupam vagas de mortos (em ordem de índice) ou vão para o fim.
        let mut cursor = 0usize;
        let mut anterior = usize::MAX;
        for b in nascimentos {
            while cursor < p.len() && p.tipo[cursor] != MORTO {
                cursor += 1;
            }
            let id = *proximo_id;
            *proximo_id += 1;
            let inercia = self.tab.inercia[b.tipo as usize];
            let vaga = cursor;
            if cursor < p.len() {
                p.id[cursor] = id;
                p.tipo[cursor] = b.tipo;
                p.x[cursor] = b.x;
                p.y[cursor] = b.y;
                p.z[cursor] = b.z;
                p.vx[cursor] = b.vx;
                p.vy[cursor] = b.vy;
                p.vz[cursor] = b.vz;
                p.massa[cursor] = inercia;
                p.energia[cursor] = 1.0;
                p.idade[cursor] = 0;
                self.lig[cursor] = [NENHUMA; 2];
                self.par[cursor] = NENHUMA;
                cursor += 1;
            } else {
                p.id.push(id);
                p.tipo.push(b.tipo);
                p.x.push(b.x);
                p.y.push(b.y);
                p.z.push(b.z);
                p.vx.push(b.vx);
                p.vy.push(b.vy);
                p.vz.push(b.vz);
                p.massa.push(inercia);
                p.energia.push(1.0);
                p.idade.push(0);
                self.lig.push([NENHUMA; 2]);
                self.par.push(NENHUMA);
                cursor = p.len();
            }
            if b.liga_anterior && anterior != usize::MAX {
                let dirigida = self.tab.dirigida(p.tipo[anterior], b.tipo);
                ligacoes::ligar_em(&mut self.lig, anterior, vaga, dirigida);
            }
            anterior = vaga;
        }

        // Compacta quando há muitas vagas.
        let mortos = p.tipo.iter().filter(|&&t| t == MORTO).count();
        if mortos > 256 && mortos * 10 > p.len() {
            compactar(p, &mut self.lig, &mut self.par);
            true
        } else {
            false
        }
    }

    /// Tira a molécula de `i` inteira do mundo (sumidouro).
    fn remover_molecula(&mut self, p: &mut Particulas, i: usize) {
        let membros = ligacoes::molecula(&self.lig, i);
        let massa = self.massa_molecula(p, &membros);
        for &k in &membros {
            self.desfazer_par(k);
            p.tipo[k] = MORTO;
            self.lig[k] = [NENHUMA; 2];
            self.usado[k] = true;
        }
        self.estado.balanco.massa_removida += massa;
    }

    /// Massa (Da) de uma molécula: soma das contas menos o que as ligações liberaram.
    pub fn massa_molecula(&self, p: &Particulas, membros: &[usize]) -> f64 {
        let mut m: f64 = membros
            .iter()
            .map(|&k| self.tab.massa[p.tipo[k] as usize] as f64)
            .sum();
        for w in membros.windows(2) {
            if let Some(l) = self.tab.ligacao(p.tipo[w[0]], p.tipo[w[1]]) {
                m -= self.tab.ligs[l].massa;
            }
        }
        m
    }

    /// Paga a energia de uma reação na célula `c`. Falha se não houver energia.
    fn pagar_energia(&mut self, delta: f32, c: usize) -> bool {
        let maximo = self.estado.config.energia.maximo;
        if delta > 0.0 {
            if self.energia[c] < delta {
                return false;
            }
            self.energia[c] -= delta;
        } else {
            self.energia[c] = (self.energia[c] - delta).min(maximo);
        }
        true
    }

    /// Liga `i` e `j` (condensação), se as duas têm vaga e não são da mesma molécula.
    ///
    /// Numa ligação dirigida, liga a ponta seguinte (3') livre de uma à ponta
    /// anterior (5') livre da outra. Pareadas não chegam aqui: ligam pelo molde.
    fn formar_ligacao(&mut self, r: usize, i: usize, j: usize, p: &Particulas) -> bool {
        let (ti, tj) = (p.tipo[i] as usize, p.tipo[j] as usize);
        if ligacoes::quantas(self.lig[i]) >= self.tab.valencia[ti]
            || ligacoes::quantas(self.lig[j]) >= self.tab.valencia[tj]
            || self.par[i] != NENHUMA
            || self.par[j] != NENHUMA
            || ligacoes::mesma_molecula(&self.lig, i, j)
        {
            return false;
        }
        let k = self.tab.reacoes[r].liga.expect("ligação") as usize;
        let dirigida = self.tab.ligs[k].dirigida;
        let livre = |a: usize, b: usize| {
            self.lig[a][ligacoes::SEGUINTE] == NENHUMA && self.lig[b][ligacoes::ANTERIOR] == NENHUMA
        };
        let (antes, depois) = if !dirigida || livre(i, j) {
            (i, j)
        } else if livre(j, i) {
            (j, i)
        } else {
            return false;
        };
        let c = self.amb.celula(p.x[i], p.y[i], p.z[i]);
        let reacao = &self.tab.reacoes[r];
        let (delta, massa) = (reacao.delta_energia, reacao.massa_implicita);
        if !self.pagar_energia(delta, c) {
            return false;
        }
        ligacoes::ligar_em(&mut self.lig, antes, depois, dirigida);
        self.estado.balanco.massa_implicita += massa;
        self.estado.contagem_ligacoes[k][0] += 1;
        true
    }

    /// Sequência (5'→3') da fita de `i`, com as letras A, G, C e U; outras
    /// espécies na cadeia aparecem como `?`. Vazia sem pareamento configurado.
    pub fn sequencia(&self, p: &Particulas, i: usize) -> String {
        let Some(t) = self.tab.par.as_ref() else {
            return String::new();
        };
        ligacoes::fita(&self.lig, i)
            .into_iter()
            .map(|k| match t.base[p.tipo[k] as usize] {
                b if (b as usize) < 4 => reacoes::LETRAS[b as usize],
                _ => '?',
            })
            .collect()
    }

    /// Se o par de `i` é Watson–Crick (A–U ou G–C).
    fn par_correto(&self, i: usize, p: &Particulas) -> bool {
        let (Some(t), j) = (self.tab.par.as_ref(), self.par[i]) else {
            return false;
        };
        if j == NENHUMA {
            return false;
        }
        let (a, b) = (
            t.base[p.tipo[i] as usize],
            t.base[p.tipo[j as usize] as usize],
        );
        matches!((a, b), (0, 3) | (3, 0) | (1, 2) | (2, 1))
    }

    /// Estabilidade do par de `i` dividida pela do melhor par (0 se sem par).
    fn qualidade_par(&self, i: usize, p: &Particulas) -> f32 {
        let (Some(t), j) = (self.tab.par.as_ref(), self.par[i]) else {
            return 0.0;
        };
        if j == NENHUMA {
            return 0.0;
        }
        let (a, b) = (
            t.base[p.tipo[i] as usize],
            t.base[p.tipo[j as usize] as usize],
        );
        if a == reacoes::SEM_BASE || b == reacoes::SEM_BASE {
            return 0.0;
        }
        let maior = t.estab.iter().copied().fold(0.0f32, f32::max);
        let q = t.estab[a as usize * 4 + b as usize] / maior;
        q * q
    }

    /// Forma o par de bases entre `i` e `j` (as duas sem par).
    fn formar_par(&mut self, i: usize, j: usize) -> bool {
        if self.par[i] != NENHUMA
            || self.par[j] != NENHUMA
            || ligacoes::ligadas(&self.lig, i, j)
            || (ligacoes::quantas(self.lig[i]) == 0 && ligacoes::quantas(self.lig[j]) == 0)
        {
            return false;
        }
        self.par[i] = j as u32;
        self.par[j] = i as u32;
        self.estado.pareamento.formados += 1;
        true
    }

    fn desfazer_par(&mut self, i: usize) {
        if i < self.par.len() && self.par[i] != NENHUMA {
            let j = self.par[i] as usize;
            self.par[i] = NENHUMA;
            if j < self.par.len() {
                self.par[j] = NENHUMA;
            }
        }
    }

    /// Cópia por molde: dois nucleotídeos pareados com posições vizinhas de
    /// uma fita (o molde) se ligam com a chance da ligação dirigida na célula
    /// vezes o fator de molde. O molde os segura alinhados, então não precisam
    /// se encostar sozinhos. A fita nova é antiparalela ao molde. Cada ligação
    /// do molde é sorteada uma vez por tick, em ordem de índice.
    fn ligar_por_molde(&mut self, p: &Particulas, semente: u64, tick: u64) {
        if self.tab.par.is_none() {
            return;
        }
        let nc = self.tab.num_celulas;
        for mi in 0..p.len() {
            let mj = self.lig[mi][ligacoes::SEGUINTE];
            if mj == NENHUMA || p.tipo[mi] == MORTO {
                continue;
            }
            let mj = mj as usize;
            let (i, j) = (self.par[mi], self.par[mj]);
            if i == NENHUMA || j == NENHUMA {
                continue;
            }
            let (i, j) = (i as usize, j as usize);
            // Molde 5'-mi-mj-3': a fita nova vai de j (antes) para i (depois).
            if self.lig[j][ligacoes::SEGUINTE] != NENHUMA
                || self.lig[i][ligacoes::ANTERIOR] != NENHUMA
                || ligacoes::mesma_molecula(&self.lig, i, j)
            {
                continue;
            }
            let (ti, tj) = (p.tipo[i], p.tipo[j]);
            let Some(&r) = self
                .tab
                .do_par(tj, ti)
                .iter()
                .find(|&&r| self.tab.reacoes[r as usize].fator_molde > 1.0)
            else {
                continue;
            };
            let r = r as usize;
            let c = self.amb.celula(p.x[i], p.y[i], p.z[i]);
            // Um par malformado deforma a hélice e trava a ligação: a chance
            // escala com a qualidade dos dois pares (estabilidade relativa ao
            // melhor par). É a principal fonte de fidelidade da cópia sem enzima.
            let qualidade = self.qualidade_par(i, p) * self.qualidade_par(j, p);
            let prob =
                (self.tab.prob[r * nc + c] * self.tab.reacoes[r].fator_molde * qualidade).min(1.0);
            let u = rng::uniforme(rng::par(
                semente,
                tick,
                p.id[i],
                p.id[j],
                rng::canal::LIGACAO_MOLDE,
            ));
            if u >= prob {
                continue;
            }
            let reacao = &self.tab.reacoes[r];
            let (delta, massa, k) = (
                reacao.delta_energia,
                reacao.massa_implicita,
                reacao.liga.expect("ligação") as usize,
            );
            if !self.pagar_energia(delta, c) {
                continue;
            }
            ligacoes::ligar_dirigida(&mut self.lig, j, i);
            self.estado.balanco.massa_implicita += massa;
            self.estado.contagem_ligacoes[k][0] += 1;
            let correta = self.par_correto(i, p) && self.par_correto(j, p);
            let cp = &mut self.estado.pareamento;
            cp.ligacoes_molde += 1;
            cp.ligacoes_molde_corretas += correta as u64;
        }
    }

    /// Pares de bases soltam com o calor. A estabilidade soma a do par, a dos
    /// vizinhos empilhados (pares seguidos na mesma dupla) e a dos íons que
    /// estabilizam a dupla; a chance cai com exp(−estabilidade).
    fn soltar_pares(&mut self, p: &Particulas, semente: u64, tick: u64) {
        let Some(t) = self.tab.par.as_ref() else {
            return;
        };
        let nc = self.tab.num_celulas;
        let mut soltar = Vec::new();
        for i in 0..p.len() {
            let j = self.par[i];
            if j == NENHUMA || (j as usize) < i || p.tipo[i] == MORTO {
                continue;
            }
            let j = j as usize;
            let (bi, bj) = (t.base[p.tipo[i] as usize], t.base[p.tipo[j] as usize]);
            if bi == reacoes::SEM_BASE || bj == reacoes::SEM_BASE {
                soltar.push(i);
                continue;
            }
            let mut estab = t.estab[bi as usize * 4 + bj as usize];
            // Empilhamento: vizinho de i pareado com vizinho de j. Só pares
            // canônicos (Watson–Crick ou oscilante) empilham: um mau
            // pareamento deforma a hélice e não ganha nem dá estabilidade.
            if estab >= 1.0 {
                for &vi in &self.lig[i] {
                    if vi != NENHUMA {
                        let pv = self.par[vi as usize];
                        if pv != NENHUMA
                            && ligacoes::ligadas(&self.lig, pv as usize, j)
                            && t.canonico(p.tipo[vi as usize], p.tipo[pv as usize])
                        {
                            estab += t.empilhamento;
                        }
                    }
                }
            }
            let c = self.amb.celula(p.x[i], p.y[i], p.z[i]);
            for &(cat, v) in &t.estabilizadores {
                if self.tab.contagem_cat[cat * nc + c] > 0 {
                    estab += v;
                }
            }
            let mut temp = self.amb.temperatura[c];
            if self.amb.zona[c] == ambiente::POCA {
                temp += t.aquecimento_secagem * self.amb.secura(c);
            }
            let arrhenius = libm::expf(
                -t.energia_ativacao / 8.314e-3 * (1.0 / temp - 1.0 / t.temperatura_referencia),
            );
            let prob = t.quebra * libm::expf(-estab) * arrhenius;
            let u = rng::uniforme(rng::par(
                semente,
                tick,
                p.id[i],
                p.id[j],
                rng::canal::PAREAMENTO,
            ));
            if u < prob {
                soltar.push(i);
            }
        }
        for i in soltar {
            self.desfazer_par(i);
            self.estado.pareamento.soltos += 1;
        }
    }

    /// Hidrólise (e fotólise) de ligações. Cada ligação é sorteada uma vez,
    /// pela ponta de menor índice, em ordem de índice.
    fn quebrar_ligacoes(&mut self, p: &Particulas, semente: u64, tick: u64) {
        let nc = self.tab.num_celulas;
        for i in 0..p.len() {
            if p.tipo[i] == MORTO {
                continue;
            }
            for s in 0..2 {
                let j = self.lig[i][s];
                if j == NENHUMA || (j as usize) < i {
                    continue;
                }
                let j = j as usize;
                let Some(k) = self.tab.ligacao(p.tipo[i], p.tipo[j]) else {
                    continue;
                };
                let r = self.tab.ligs[k].r_quebra as usize;
                let c = self.amb.celula(p.x[i], p.y[i], p.z[i]);
                let prob = self.tab.prob[r * nc + c];
                if prob <= 0.0 {
                    continue;
                }
                let u = rng::uniforme(rng::par(
                    semente,
                    tick,
                    p.id[i],
                    p.id[j],
                    rng::canal::QUEBRA,
                ));
                if u < prob && self.pagar_energia(self.tab.reacoes[r].delta_energia, c) {
                    if self.tab.ligs[k].dirigida {
                        ligacoes::desligar_dirigida(&mut self.lig, i, j);
                    } else {
                        ligacoes::desligar(&mut self.lig, i, j);
                    }
                    self.estado.balanco.massa_implicita -= self.tab.ligs[k].massa;
                    self.estado.contagem_ligacoes[k][1] += 1;
                }
            }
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
        let c = self.amb.celula(p.x[i], p.y[i], p.z[i]);
        if !self.pagar_energia(self.tab.reacoes[r].delta_energia, c) {
            return false;
        }
        let reacao = &self.tab.reacoes[r];
        // Vagas dos reagentes, na ordem da reação.
        let vagas: Vec<usize> = match j {
            Some(j) if p.tipo[i] == reacao.a => vec![i, j],
            Some(j) => vec![j, i],
            None => vec![i],
        };
        // Velocidade do centro de massa (momento conservado).
        let (mut mx, mut my, mut mz, mut mt) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for &v in &vagas {
            let m = self.tab.massa[p.tipo[v] as usize];
            mx += m * p.vx[v];
            my += m * p.vy[v];
            mz += m * p.vz[v];
            mt += m;
        }
        let (vx, vy, vz) = (mx / mt, my / mt, mz / mt);
        let base = vagas[0];
        let (bx, by, bz) = (p.x[base], p.y[base], p.z[base]);
        let raio_base = self.tab.raio[p.tipo[base] as usize];
        for (k, &prod) in reacao.produtos.iter().enumerate() {
            if let Some(&v) = vagas.get(k) {
                p.tipo[v] = prod;
                p.massa[v] = self.tab.inercia[prod as usize];
                p.vx[v] = vx;
                p.vy[v] = vy;
                p.vz[v] = vz;
                p.idade[v] = 0;
            } else {
                // Produto extra: nasce encostado na molécula base, em direção sorteada.
                let bits = rng::contador(
                    semente,
                    tick,
                    p.id[base] ^ (k as u32) << 24,
                    rng::canal::POSICAO,
                );
                let dir = crate::geometria::direcao(bits, self.amb.tres_d);
                let d = raio_base + self.tab.raio[prod as usize];
                let largura = self.estado.config.mundo.largura;
                let altura = self.estado.config.mundo.altura;
                let profundidade = self.estado.config.mundo.profundidade;
                nascimentos.push(Nascimento {
                    tipo: prod,
                    x: (bx + d * dir[0]).rem_euclid(largura),
                    y: (by + d * dir[1]).clamp(0.0, altura),
                    z: (bz + d * dir[2]).clamp(0.0, profundidade),
                    vx,
                    vy,
                    vz,
                    liga_anterior: false,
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
            let molde = cfg.molde(&inj.especie).expect("validado");
            let massa = self.massa_molde(&molde);
            for q in 0..quantas {
                let bits = rng::contador(semente, tick, base + 1 + q, rng::canal::FONTES ^ 0xF1);
                let c = celulas[((bits >> 32) as usize * celulas.len()) >> 32];
                let [cx, cy, cz] = self.amb.coordenadas(c);
                let fx = rng::uniforme(bits);
                let fy = rng::uniforme(bits.rotate_left(24));
                let x0 = (cx as f32 + fx) * self.amb.tam_x;
                let y0 = (cy as f32 + fy) * self.amb.tam_y;
                let (z0, dir) = if self.amb.tres_d {
                    let extra = rng::misturar(bits);
                    let fz = rng::uniforme(extra);
                    (
                        (cz as f32 + fz) * self.amb.tam_z,
                        crate::geometria::direcao(extra.rotate_left(24), true),
                    )
                } else {
                    let ang = core::f32::consts::TAU * rng::uniforme(bits.rotate_left(48));
                    (0.0, [libm::cosf(ang), libm::sinf(ang), 0.0])
                };
                let pos = enfileirar(&self.tab.raio, &molde, [x0, y0, z0], dir);
                for (k, (&t, [x, y, z])) in molde.iter().zip(pos).enumerate() {
                    nascimentos.push(Nascimento {
                        tipo: t,
                        x: x.clamp(0.0, cfg.mundo.largura),
                        y: y.clamp(0.0, cfg.mundo.altura),
                        z: z.clamp(0.0, cfg.mundo.profundidade),
                        vx: 0.0,
                        vy: 0.0,
                        vz: 0.0,
                        liga_anterior: k > 0,
                    });
                }
                self.estado.balanco.massa_injetada += massa;
            }
        }
    }

    /// Massa (Da) de uma molécula feita pelo molde (contas ligadas em cadeia).
    pub fn massa_molde(&self, molde: &[u8]) -> f64 {
        let mut m: f64 = molde
            .iter()
            .map(|&t| self.tab.massa[t as usize] as f64)
            .sum();
        for w in molde.windows(2) {
            if let Some(l) = self.tab.ligacao(w[0], w[1]) {
                m -= self.tab.ligs[l].massa;
            }
        }
        m
    }

    /// Intervenção: coloca `quantidade` moléculas num disco, ou numa esfera em
    /// 3D (gravada na cadeia).
    /// `molde` são as espécies das contas (uma, ou várias para um composto).
    #[allow(clippy::too_many_arguments)]
    pub fn injetar(
        &mut self,
        p: &mut Particulas,
        proximo_id: &mut u32,
        molde: &[u8],
        quantidade: u32,
        centro: [f32; 3],
        raio: f32,
        semente: u64,
        tick: u64,
    ) {
        let (largura, altura, profundidade) = (
            self.estado.config.mundo.largura,
            self.estado.config.mundo.altura,
            self.estado.config.mundo.profundidade,
        );
        self.lig.resize(p.len(), [NENHUMA; 2]);
        self.par.resize(p.len(), NENHUMA);
        let massa = self.massa_molde(molde);
        for q in 0..quantidade {
            let bits = rng::contador(semente, tick, q, rng::canal::POSICAO ^ 0x1717);
            let (origem, dir) = if self.amb.tres_d {
                // Uniforme na esfera: direção uniforme e raio ∝ u^(1/3).
                let extra = rng::misturar(bits);
                let lado = crate::geometria::direcao(bits, true);
                let d = raio * libm::cbrtf(rng::uniforme(extra));
                (
                    [
                        centro[0] + d * lado[0],
                        centro[1] + d * lado[1],
                        centro[2] + d * lado[2],
                    ],
                    crate::geometria::direcao(extra.rotate_left(24), true),
                )
            } else {
                let ang = core::f32::consts::TAU * rng::uniforme(bits);
                let d = raio * rng::uniforme(bits.rotate_left(24)).sqrt();
                let giro = core::f32::consts::TAU * rng::uniforme(bits.rotate_left(48));
                (
                    [
                        centro[0] + d * libm::cosf(ang),
                        centro[1] + d * libm::sinf(ang),
                        0.0,
                    ],
                    [libm::cosf(giro), libm::sinf(giro), 0.0],
                )
            };
            let pos = enfileirar(&self.tab.raio, molde, origem, dir);
            for (k, (&t, [x, y, z])) in molde.iter().zip(pos).enumerate() {
                let id = *proximo_id;
                *proximo_id += 1;
                p.id.push(id);
                p.tipo.push(t);
                p.x.push(x.clamp(0.0, largura));
                p.y.push(y.clamp(0.0, altura));
                p.z.push(z.clamp(0.0, profundidade));
                p.vx.push(0.0);
                p.vy.push(0.0);
                p.vz.push(0.0);
                p.massa.push(self.tab.inercia[t as usize]);
                p.energia.push(1.0);
                p.idade.push(0);
                self.lig.push([NENHUMA; 2]);
                self.par.push(NENHUMA);
                if k > 0 {
                    let n = p.len();
                    let dirigida = self.tab.dirigida(molde[k - 1], t);
                    ligacoes::ligar_em(&mut self.lig, n - 2, n - 1, dirigida);
                }
            }
            self.estado.balanco.massa_injetada += massa;
        }
    }

    /// Massa (Da) somada das partículas vivas, descontando o que as ligações
    /// liberaram ao se formar.
    pub fn massa_particulas(&self, p: &Particulas) -> f64 {
        let mut m: f64 = p
            .tipo
            .iter()
            .filter(|&&t| t != MORTO)
            .map(|&t| self.tab.massa[t as usize] as f64)
            .sum();
        for (i, l) in self.lig.iter().enumerate() {
            for &j in l {
                if j != NENHUMA && (j as usize) > i {
                    let k = self
                        .tab
                        .ligacao(p.tipo[i], p.tipo[j as usize])
                        .expect("ligação válida");
                    m -= self.tab.ligs[k].massa;
                }
            }
        }
        m
    }
}

/// Remove as partículas mortas mantendo a ordem das vivas (e reaponta as ligações).
pub fn compactar(p: &mut Particulas, lig: &mut Vec<[u32; 2]>, par: &mut Vec<u32>) {
    let manter: Vec<bool> = p.tipo.iter().map(|&t| t != MORTO).collect();
    let mut novo = vec![NENHUMA; manter.len()];
    let mut k = 0u32;
    for (i, &m) in manter.iter().enumerate() {
        if m {
            novo[i] = k;
            k += 1;
        }
    }
    lig.resize(manter.len(), [NENHUMA; 2]);
    ligacoes::reindexar(lig, &manter, &novo);
    par.resize(manter.len(), NENHUMA);
    let mut k = 0;
    par.retain(|_| {
        let m = manter[k];
        k += 1;
        m
    });
    for v in par.iter_mut() {
        if *v != NENHUMA {
            *v = novo[*v as usize];
        }
    }
    macro_rules! filtrar {
        ($($c:ident),*) => {$(
            let mut k = 0;
            p.$c.retain(|_| { let m = manter[k]; k += 1; m });
        )*};
    }
    filtrar!(id, tipo, x, y, z, vx, vy, vz, massa, energia, idade);
}
