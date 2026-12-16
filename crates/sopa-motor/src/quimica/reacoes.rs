//! Reações compiladas e tabelas de probabilidade por célula.
//!
//! A taxa segue Arrhenius: probabilidade base × exp(−Ea/R · (1/T − 1/T_ref))
//! × fator da zona × UV (se fotoquímica) × água^expoente × catalisadores.
//! Reações endérgicas só acontecem onde há energia local para pagar o custo.

use super::ambiente::{Ambiente, POCA};
use super::config::{ConfigQuimica, Fase};

/// Constante dos gases (kJ/(mol·K)).
const R: f32 = 8.314e-3;

#[derive(Clone, Debug)]
pub struct Reacao {
    pub a: u8,
    pub b: Option<u8>,
    pub produtos: Vec<u8>,
    /// Massa (Da) que sai das partículas para subprodutos não simulados
    /// (negativa se a reação consome água, por exemplo).
    pub massa_implicita: f64,
    pub delta_energia: f32,
    catalisadores: Vec<(usize, f32)>,
    expoente_agua: f32,
    /// Parte da probabilidade que não muda com o tempo, por célula.
    estatica: Vec<f32>,
}

/// Tabelas derivadas da configuração (não fazem parte do estado).
#[derive(Clone, Debug, Default)]
pub struct Tabelas {
    pub reacoes: Vec<Reacao>,
    /// Para o par (a, b): `pares[a * n + b]` = (início, quantidade) em `lista_pares`.
    pares: Vec<(u32, u32)>,
    lista_pares: Vec<u16>,
    /// Reações de um reagente só, por espécie.
    pub uni: Vec<Vec<u16>>,
    pub n: usize,
    pub massa: Vec<f32>,
    pub inercia: Vec<f32>,
    pub raio: Vec<f32>,
    pub fase: Vec<Fase>,
    pub grupo: Vec<u8>,
    pub grupos: Vec<String>,
    /// Espécies que catalisam alguma reação, e o índice delas nessa lista.
    pub catalisadoras: Vec<u8>,
    indice_cat: Vec<u8>,
    /// Quantas catalisadoras de cada tipo há em cada célula (cat × célula).
    pub contagem_cat: Vec<u16>,
    /// Probabilidade no tick atual, reação × célula.
    pub prob: Vec<f32>,
    pub num_celulas: usize,
    /// Escape no topo: (faixa, probabilidade) por espécie.
    pub escape: Vec<(f32, f32)>,
}

impl Tabelas {
    pub fn novas(cfg: &ConfigQuimica, amb: &Ambiente) -> Self {
        let n = cfg.especies.len();
        let idx = |nome: &str| cfg.indice_especie(nome).expect("validado");
        let mut grupos: Vec<String> = Vec::new();
        let grupo = cfg
            .especies
            .iter()
            .map(|e| match grupos.iter().position(|g| *g == e.grupo) {
                Some(i) => i as u8,
                None => {
                    grupos.push(e.grupo.clone());
                    (grupos.len() - 1) as u8
                }
            })
            .collect();
        let mut catalisadoras: Vec<u8> = Vec::new();
        for r in &cfg.reacoes {
            for c in r.catalisadores.keys() {
                let i = idx(c);
                if !catalisadoras.contains(&i) {
                    catalisadoras.push(i);
                }
            }
        }
        catalisadoras.sort_unstable();
        let mut indice_cat = vec![u8::MAX; n];
        for (k, &c) in catalisadoras.iter().enumerate() {
            indice_cat[c as usize] = k as u8;
        }
        let nc = amb.num_celulas();
        let t_ref = cfg.fisica.temperatura_referencia;
        let reacoes: Vec<Reacao> = cfg
            .reacoes
            .iter()
            .map(|r| {
                let massa_implicita = r
                    .subprodutos
                    .iter()
                    .map(|(s, &q)| cfg.massa_subproduto(s).expect("validado") as f64 * q as f64)
                    .sum();
                let estatica = (0..nc)
                    .map(|c| {
                        let t = amb.temperatura[c];
                        let arrhenius =
                            libm::expf(-r.energia_ativacao / R * (1.0 / t - 1.0 / t_ref));
                        let zona = super::config::ZONAS[amb.zona[c] as usize];
                        let fz = r.zonas.get(zona).copied().unwrap_or(1.0);
                        let uv = if r.uv { amb.uv[c] } else { 1.0 };
                        // A água fora das poças não muda: entra já aqui.
                        let agua = if amb.zona[c] != POCA && r.expoente_agua != 0.0 {
                            libm::powf(amb.agua[c].max(1e-3), r.expoente_agua)
                        } else {
                            1.0
                        };
                        r.probabilidade * arrhenius * fz * uv * agua
                    })
                    .collect();
                Reacao {
                    a: idx(&r.reagentes[0]),
                    b: r.reagentes.get(1).map(|s| idx(s)),
                    produtos: r.produtos.iter().map(|s| idx(s)).collect(),
                    massa_implicita,
                    delta_energia: r.delta_energia,
                    catalisadores: r
                        .catalisadores
                        .iter()
                        .map(|(c, &f)| (indice_cat[idx(c) as usize] as usize, f))
                        .collect(),
                    expoente_agua: r.expoente_agua,
                    estatica,
                }
            })
            .collect();

        let mut por_par: Vec<Vec<u16>> = vec![Vec::new(); n * n];
        let mut uni = vec![Vec::new(); n];
        for (k, r) in reacoes.iter().enumerate() {
            match r.b {
                Some(b) => {
                    let (a, b) = (r.a as usize, b as usize);
                    por_par[a * n + b].push(k as u16);
                    if a != b {
                        por_par[b * n + a].push(k as u16);
                    }
                }
                None => uni[r.a as usize].push(k as u16),
            }
        }
        let mut pares = Vec::with_capacity(n * n);
        let mut lista_pares = Vec::new();
        for l in por_par {
            pares.push((lista_pares.len() as u32, l.len() as u32));
            lista_pares.extend(l);
        }
        let mut escape = vec![(0.0, 0.0); n];
        for e in &cfg.escapes {
            escape[idx(&e.especie) as usize] = (e.faixa_topo, e.probabilidade);
        }
        Self {
            prob: vec![0.0; reacoes.len() * nc],
            contagem_cat: vec![0; catalisadoras.len() * nc],
            reacoes,
            pares,
            lista_pares,
            uni,
            n,
            massa: cfg.especies.iter().map(|e| e.massa).collect(),
            inercia: super::propriedades::inercia(cfg),
            raio: cfg.especies.iter().map(|e| e.raio).collect(),
            fase: cfg.especies.iter().map(|e| e.fase).collect(),
            grupo,
            grupos,
            catalisadoras,
            indice_cat,
            num_celulas: nc,
            escape,
        }
    }

    /// Reações possíveis entre as espécies `a` e `b`.
    #[inline(always)]
    pub fn do_par(&self, a: u8, b: u8) -> &[u16] {
        let (i, q) = self.pares[a as usize * self.n + b as usize];
        &self.lista_pares[i as usize..(i + q) as usize]
    }

    pub fn tem_par(&self, a: u8, b: u8) -> bool {
        self.pares[a as usize * self.n + b as usize].1 > 0
    }

    /// Conta as catalisadoras por célula.
    pub fn contar_catalisadores(&mut self, amb: &Ambiente, tipo: &[u8], x: &[f32], y: &[f32]) {
        self.contagem_cat.fill(0);
        if self.catalisadoras.is_empty() {
            return;
        }
        let nc = self.num_celulas;
        for i in 0..tipo.len() {
            let t = tipo[i];
            if t as usize >= self.n {
                continue;
            }
            let k = self.indice_cat[t as usize];
            if k != u8::MAX {
                let c = amb.celula(x[i], y[i]);
                let v = &mut self.contagem_cat[k as usize * nc + c];
                *v = v.saturating_add(1);
            }
        }
    }

    /// Recalcula as probabilidades do tick (água das poças, catalisadores, energia).
    pub fn atualizar_probabilidades(&mut self, amb: &Ambiente, energia: &[f32]) {
        let nc = self.num_celulas;
        for (k, r) in self.reacoes.iter().enumerate() {
            let linha = &mut self.prob[k * nc..(k + 1) * nc];
            for c in 0..nc {
                let mut p = r.estatica[c];
                if p == 0.0 {
                    linha[c] = 0.0;
                    continue;
                }
                if r.delta_energia > 0.0 && energia[c] < r.delta_energia {
                    linha[c] = 0.0;
                    continue;
                }
                if amb.zona[c] == POCA && r.expoente_agua != 0.0 {
                    p *= libm::powf(amb.agua[c].max(1e-3), r.expoente_agua);
                }
                for &(cat, f) in &r.catalisadores {
                    if self.contagem_cat[cat * nc + c] > 0 {
                        p *= f;
                    }
                }
                linha[c] = p.min(1.0);
            }
        }
    }
}
