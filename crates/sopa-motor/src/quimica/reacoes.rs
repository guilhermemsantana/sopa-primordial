//! Reações compiladas e tabelas de probabilidade por célula.
//!
//! A taxa segue Arrhenius: probabilidade base × exp(−Ea/R · (1/T − 1/T_ref))
//! × fator da zona × UV (se fotoquímica) × água^expoente × catalisadores.
//! Reações endérgicas só acontecem onde há energia local para pagar o custo.

use std::collections::BTreeMap;

use super::ambiente::{Ambiente, POCA};
use super::config::{Atividade, ConfigQuimica, Fase};
use super::dobramento::{Motivo, letras};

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
    /// Forma (ou quebra, se `quebra`) uma ligação deste tipo, sem trocar espécies.
    pub liga: Option<u8>,
    pub quebra: bool,
    /// Forma um par de bases (vaga de pareamento), sem trocar espécies.
    pub pareia: bool,
    /// Multiplica a probabilidade quando os dois monômeros estão pareados em
    /// posições vizinhas de um molde (só na ligação dirigida; 1 nas outras).
    pub fator_molde: f32,
    catalisadores: Vec<(usize, f32)>,
    /// Ribozimas que aceleram esta reação: (índice da ribozima, fator).
    ribozimas: Vec<(usize, f32)>,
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
    /// Ligações covalentes.
    pub valencia: Vec<u8>,
    pub rigidez: Vec<f32>,
    /// Tipo de ligação entre as espécies a e b: `tipo_lig[a * n + b]` (u8::MAX = nenhuma).
    pub tipo_lig: Vec<u8>,
    pub ligs: Vec<TipoLigacao>,
    /// Se a reação forma ligação (por índice de reação).
    pub e_ligacao: Vec<bool>,
    /// Mobilidade (1 − adsorção) por zona e espécie: `mobilidade[zona * n + tipo]`.
    pub mobilidade: Vec<f32>,
    /// Sumidouros: (zona, probabilidade) por espécie.
    pub sumidouro: Vec<Vec<(u8, f32)>>,
    /// Pareamento de bases (None sem a seção `[pareamento]`).
    pub par: Option<TabelaPareamento>,
    /// Motivos das ribozimas (na ordem da configuração).
    pub motivos: Vec<Motivo>,
    pub atividade: Vec<Atividade>,
    pub fator_ribozima: Vec<f32>,
    /// Ribozimas ativas em cada célula (ribozima × célula).
    pub contagem_ribo: Vec<u16>,
}

/// Base de cada espécie no pareamento.
pub const SEM_BASE: u8 = u8::MAX;
pub const LETRAS: [char; 4] = ['A', 'G', 'C', 'U'];

/// Parâmetros do pareamento já indexados.
#[derive(Clone, Debug)]
pub struct TabelaPareamento {
    /// Base (0 = A, 1 = G, 2 = C, 3 = U) por espécie; [`SEM_BASE`] se não pareia.
    pub base: Vec<u8>,
    /// Estabilidade do par de bases `estab[a * 4 + b]`.
    pub estab: [f32; 16],
    pub quebra: f32,
    pub energia_ativacao: f32,
    pub empilhamento: f32,
    /// (índice em `catalisadoras`, estabilidade extra).
    pub estabilizadores: Vec<(usize, f32)>,
    pub mola: f32,
    pub aquecimento_secagem: f32,
    pub temperatura_referencia: f32,
    /// (haste mínima, temperatura de fusão) do grampo, se há competição.
    pub grampo: Option<(usize, f32)>,
    /// Multiplica a hidrólise de ligações dentro de hélices (1 = sem proteção).
    pub protecao_helice: f32,
    pub extensao_molde: u32,
}

impl TabelaPareamento {
    /// Par canônico entre duas espécies: Watson–Crick ou oscilante (G–U),
    /// isto é, estabilidade própria de pelo menos 1.
    pub fn canonico(&self, a: u8, b: u8) -> bool {
        let (x, y) = (self.base[a as usize], self.base[b as usize]);
        x != SEM_BASE && y != SEM_BASE && self.estab[x as usize * 4 + y as usize] >= 1.0
    }
}

#[derive(Clone, Debug)]
pub struct TipoLigacao {
    /// Com sentido (5'→3'): vagas fixas, ver [`super::ligacoes`].
    pub dirigida: bool,
    pub mola: f32,
    /// Massa (Da) liberada ao formar e consumida ao quebrar.
    pub massa: f64,
    /// Índice da reação de quebra em `reacoes`.
    pub r_quebra: u16,
}

/// Campos comuns de uma taxa (reação ou ligação).
struct Taxa<'a> {
    probabilidade: f32,
    energia_ativacao: f32,
    delta_energia: f32,
    catalisadores: &'a BTreeMap<String, f32>,
    zonas: &'a BTreeMap<String, f32>,
    uv: bool,
    expoente_agua: f32,
}

impl<'a> From<&'a super::config::CfgTaxa> for Taxa<'a> {
    fn from(t: &'a super::config::CfgTaxa) -> Self {
        Self {
            probabilidade: t.probabilidade,
            energia_ativacao: t.energia_ativacao,
            delta_energia: t.delta_energia,
            catalisadores: &t.catalisadores,
            zonas: &t.zonas,
            uv: t.uv,
            expoente_agua: t.expoente_agua,
        }
    }
}

impl<'a> From<&'a super::config::CfgReacao> for Taxa<'a> {
    fn from(t: &'a super::config::CfgReacao) -> Self {
        Self {
            probabilidade: t.probabilidade,
            energia_ativacao: t.energia_ativacao,
            delta_energia: t.delta_energia,
            catalisadores: &t.catalisadores,
            zonas: &t.zonas,
            uv: t.uv,
            expoente_agua: t.expoente_agua,
        }
    }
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
        if let Some(pa) = &cfg.pareamento {
            for c in pa.estabilizadores.keys() {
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
        let compilar = |t: Taxa, a: u8, b: Option<u8>, produtos: Vec<u8>, massa_implicita: f64| {
            let encontros = if b.is_some() {
                cfg.fisica.encontros
            } else {
                1.0
            };
            let estatica = (0..nc)
                .map(|c| {
                    let temp = amb.temperatura[c];
                    let arrhenius =
                        libm::expf(-t.energia_ativacao / R * (1.0 / temp - 1.0 / t_ref));
                    let zona = super::config::ZONAS[amb.zona[c] as usize];
                    let fz = t.zonas.get(zona).copied().unwrap_or(1.0);
                    let uv = if t.uv { amb.uv[c] } else { 1.0 };
                    // A água fora das poças não muda: entra já aqui.
                    let agua = if amb.zona[c] != POCA && t.expoente_agua != 0.0 {
                        libm::powf(amb.agua[c].max(1e-3), t.expoente_agua)
                    } else {
                        1.0
                    };
                    t.probabilidade * arrhenius * fz * uv * agua * encontros
                })
                .collect();
            Reacao {
                a,
                b,
                produtos,
                massa_implicita,
                delta_energia: t.delta_energia,
                liga: None,
                quebra: false,
                pareia: false,
                fator_molde: 1.0,
                ribozimas: Vec::new(),
                catalisadores: t
                    .catalisadores
                    .iter()
                    .map(|(c, &f)| (indice_cat[idx(c) as usize] as usize, f))
                    .collect(),
                expoente_agua: t.expoente_agua,
                estatica,
            }
        };
        let mut reacoes: Vec<Reacao> = cfg
            .reacoes
            .iter()
            .map(|r| {
                let massa_implicita = r
                    .subprodutos
                    .iter()
                    .map(|(s, &q)| cfg.massa_subproduto(s).expect("validado") as f64 * q as f64)
                    .sum();
                compilar(
                    Taxa::from(r),
                    idx(&r.reagentes[0]),
                    r.reagentes.get(1).map(|s| idx(s)),
                    r.produtos.iter().map(|s| idx(s)).collect(),
                    massa_implicita,
                )
            })
            .collect();

        // Ligações: uma reação de formação por par de espécies e uma de quebra.
        let mut tipo_lig = vec![u8::MAX; n * n];
        let mut ligs = Vec::new();
        for (k, l) in cfg.ligacoes.iter().enumerate() {
            let massa = cfg.massa_ligacao(l);
            let esp: Vec<u8> = l.especies.iter().map(|e| idx(e)).collect();
            for (x, &a) in esp.iter().enumerate() {
                for &b in &esp[x..] {
                    tipo_lig[a as usize * n + b as usize] = k as u8;
                    tipo_lig[b as usize * n + a as usize] = k as u8;
                    if let Some(f) = &l.formacao {
                        let mut r = compilar(Taxa::from(f), a, Some(b), vec![a, b], massa);
                        r.liga = Some(k as u8);
                        if l.dirigida
                            && let Some(pa) = &cfg.pareamento
                        {
                            r.fator_molde = pa.fator_molde;
                        }
                        // Peptidil-transferase: acelera a formação desta ligação.
                        for (z, rb) in cfg.ribozimas.iter().enumerate() {
                            if rb.atividade == Atividade::PeptidilTransferase
                                && rb.ligacao == l.nome
                            {
                                r.ribozimas.push((z, rb.fator));
                            }
                        }
                        reacoes.push(r);
                    }
                }
            }
            let mut r = compilar(Taxa::from(&l.quebra), esp[0], None, Vec::new(), -massa);
            r.liga = Some(k as u8);
            r.quebra = true;
            ligs.push(TipoLigacao {
                dirigida: l.dirigida,
                mola: l.mola,
                massa,
                r_quebra: reacoes.len() as u16,
            });
            reacoes.push(r);
        }
        // Pareamento: uma reação de formação de par por par de espécies com base.
        let par = cfg.pareamento.as_ref().map(|pa| {
            let mut base = vec![SEM_BASE; n];
            for (e, letra) in &pa.bases {
                let c = letra.chars().next().expect("validado");
                base[idx(e) as usize] =
                    LETRAS.iter().position(|&l| l == c).expect("validado") as u8;
            }
            let mut estab = [pa.outros; 16];
            for (k, v) in &pa.estabilidade {
                let cs: Vec<char> = k.chars().collect();
                let a = LETRAS.iter().position(|&l| l == cs[0]).expect("validado");
                let b = LETRAS.iter().position(|&l| l == cs[1]).expect("validado");
                estab[a * 4 + b] = *v;
                estab[b * 4 + a] = *v;
            }
            let maior = estab.iter().copied().fold(f32::MIN, f32::max).max(1e-6);
            let vazio = BTreeMap::new();
            let zonas: BTreeMap<String, f32> = [("atmosfera".to_string(), 0.0)].into();
            let com_base: Vec<u8> = (0..n as u8)
                .filter(|&t| base[t as usize] != SEM_BASE)
                .collect();
            for (x, &a) in com_base.iter().enumerate() {
                for &b in &com_base[x..] {
                    let e = estab[base[a as usize] as usize * 4 + base[b as usize] as usize];
                    let t = Taxa {
                        probabilidade: pa.probabilidade * e / maior,
                        energia_ativacao: 0.0,
                        delta_energia: 0.0,
                        catalisadores: &vazio,
                        zonas: &zonas,
                        uv: false,
                        expoente_agua: 0.0,
                    };
                    let mut r = compilar(t, a, Some(b), vec![a, b], 0.0);
                    r.pareia = true;
                    reacoes.push(r);
                }
            }
            TabelaPareamento {
                base,
                estab,
                quebra: pa.quebra,
                energia_ativacao: pa.energia_ativacao,
                empilhamento: pa.empilhamento,
                estabilizadores: pa
                    .estabilizadores
                    .iter()
                    .map(|(e, &v)| (indice_cat[idx(e) as usize] as usize, v))
                    .collect(),
                mola: pa.mola,
                aquecimento_secagem: pa.aquecimento_secagem,
                temperatura_referencia: cfg.fisica.temperatura_referencia,
                grampo: pa.grampo.as_ref().map(|g| (g.haste_min as usize, g.fusao)),
                protecao_helice: pa.protecao_helice,
                extensao_molde: pa.extensao_molde,
            }
        });
        assert!(reacoes.len() < u16::MAX as usize, "reações demais");
        let mut mobilidade = vec![1.0f32; super::config::ZONAS.len() * n];
        for (z, nome) in super::config::ZONAS.iter().enumerate() {
            if let Some(props) = cfg.ambiente.zonas.get(*nome) {
                for (t, e) in cfg.especies.iter().enumerate() {
                    if let Some(a) = props.adsorcao.get(&e.grupo) {
                        mobilidade[z * n + t] = 1.0 - a;
                    }
                }
            }
        }
        let e_ligacao: Vec<bool> = reacoes.iter().map(|r| r.liga.is_some()).collect();
        let mut sumidouro = vec![Vec::new(); n];
        for s in &cfg.sumidouros {
            let z = super::ambiente::indice_zona(&s.zona).expect("validado");
            sumidouro[idx(&s.especie) as usize].push((z, s.probabilidade));
        }

        let mut por_par: Vec<Vec<u16>> = vec![Vec::new(); n * n];
        let mut uni = vec![Vec::new(); n];
        for (k, r) in reacoes.iter().enumerate() {
            if r.quebra {
                continue;
            }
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
            valencia: cfg.especies.iter().map(|e| e.valencia).collect(),
            rigidez: cfg.especies.iter().map(|e| e.rigidez).collect(),
            tipo_lig,
            ligs,
            sumidouro,
            e_ligacao,
            mobilidade,
            par,
            motivos: cfg
                .ribozimas
                .iter()
                .map(|r| Motivo {
                    motivo: letras(&r.motivo).expect("validado"),
                    haste_min: r.haste_min as usize,
                })
                .collect(),
            atividade: cfg.ribozimas.iter().map(|r| r.atividade).collect(),
            fator_ribozima: cfg.ribozimas.iter().map(|r| r.fator).collect(),
            contagem_ribo: vec![0; cfg.ribozimas.len() * nc],
        }
    }

    /// Reações possíveis entre as espécies `a` e `b`.
    #[inline(always)]
    pub fn do_par(&self, a: u8, b: u8) -> &[u16] {
        let (i, q) = self.pares[a as usize * self.n + b as usize];
        &self.lista_pares[i as usize..(i + q) as usize]
    }

    /// Tipo de ligação entre as espécies `a` e `b`.
    #[inline(always)]
    pub fn ligacao(&self, a: u8, b: u8) -> Option<usize> {
        let k = self.tipo_lig[a as usize * self.n + b as usize];
        (k != u8::MAX).then_some(k as usize)
    }

    /// Se a ligação entre as espécies `a` e `b` é dirigida.
    #[inline(always)]
    pub fn dirigida(&self, a: u8, b: u8) -> bool {
        self.ligacao(a, b).is_some_and(|k| self.ligs[k].dirigida)
    }

    pub fn tem_par(&self, a: u8, b: u8) -> bool {
        self.pares[a as usize * self.n + b as usize].1 > 0
    }

    /// Conta as catalisadoras por célula.
    pub fn contar_catalisadores(&mut self, amb: &Ambiente, tipo: &[u8], pos: [&[f32]; 3]) {
        let [x, y, z] = pos;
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
                let c = amb.celula(x[i], y[i], z[i]);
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
                for &(z, f) in &r.ribozimas {
                    if self.contagem_ribo[z * nc + c] > 0 {
                        p *= f;
                    }
                }
                linha[c] = p.min(1.0);
            }
        }
    }
}
