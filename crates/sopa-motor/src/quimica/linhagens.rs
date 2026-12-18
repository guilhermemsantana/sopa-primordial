//! Linhagens de RNA: quem copiou quem.
//!
//! Cada nucleotídeo guarda dois números ([`Origem`]): o registro da fita a que
//! pertence e o registro do molde que o guiou quando foi ligado por cópia.
//! Uma fita livre (sem pares com outras moléculas) cujas letras vieram, quase
//! todas, do mesmo molde vira um registro novo, filho daquele molde. Uma fita
//! que serve de molde sem ter registro vira a raiz de uma família.
//!
//! A família (raiz) persiste se continua tendo cópias vivas; a transição para
//! a fase 2 é a primeira família com `geracoes_transicao` gerações de cópia e
//! cópias vivas sem interrupção por `ticks_transicao` ticks.

use serde::{Deserialize, Serialize};

use super::config::CfgLinhagens;

/// Sem registro.
pub const NENHUM: u32 = u32::MAX;

/// [registro da fita, registro do molde que guiou a cópia] de cada partícula.
pub type Origem = [u32; 2];
pub const SEM_ORIGEM: Origem = [NENHUM, NENHUM];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Registro {
    pub id: u32,
    /// Molde de que foi copiada (None = raiz).
    pub pai: Option<u32>,
    /// Raiz da família.
    pub familia: u32,
    /// 0 na raiz; cada cópia soma 1 (a fita complementar é a geração ímpar).
    pub geracao: u32,
    /// 5'→3' (A, G, C, U).
    pub sequencia: String,
    pub nascimento: u64,
    /// Índice da ribozima (na configuração) que a fita dobrada apresenta.
    pub ribozima: Option<u8>,
    /// Cópias livres desta sequência vivas agora.
    pub vivas: u32,
    /// Fita do pai que mudou depois de pronta (ganhou ou perdeu letras nas
    /// pontas, trocou uma base), sem ser copiada: mesma geração do pai.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub variante: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Familia {
    pub raiz: u32,
    /// Desde quando há cópias vivas sem interrupção.
    pub viva_desde: Option<u64>,
    pub geracao_max: u32,
    pub vivas: u32,
    pub registros: u32,
    /// Registros com motivo de ribozima.
    pub ribozimas: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transicao {
    pub tick: u64,
    pub familia: u32,
    pub geracao: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Linhagens {
    /// Em ordem de id.
    pub registros: Vec<Registro>,
    pub proximo_id: u32,
    /// Em ordem de raiz.
    pub familias: Vec<Familia>,
    pub transicao: Option<Transicao>,
}

impl Linhagens {
    pub fn vazia(&self) -> bool {
        self.registros.is_empty() && self.transicao.is_none()
    }

    pub fn registro(&self, id: u32) -> Option<&Registro> {
        self.registros
            .binary_search_by_key(&id, |r| r.id)
            .ok()
            .map(|k| &self.registros[k])
    }

    /// Registro de uma sequência: reaproveita o que já existe com o mesmo pai
    /// e a mesma sequência (um registro é um tipo de fita na árvore; as
    /// cópias vivas dele são contadas em `vivas`). Devolve None no limite.
    pub fn registrar(
        &mut self,
        cfg: &CfgLinhagens,
        pai: Option<u32>,
        sequencia: String,
        ribozima: Option<u8>,
        tick: u64,
    ) -> Option<u32> {
        if let Some(r) = self
            .registros
            .iter()
            .find(|r| r.pai == pai && r.sequencia == sequencia)
        {
            return Some(r.id);
        }
        self.criar(cfg, pai, sequencia, ribozima, tick, false)
    }

    /// Registro de uma fita que era cópia de `base` e mudou sem ser copiada
    /// (uma letra a mais na ponta, um pedaço hidrolisado). Fica na família e
    /// na geração de `base`; a próxima cópia dela conta uma geração a mais.
    pub fn registrar_variante(
        &mut self,
        cfg: &CfgLinhagens,
        base: u32,
        sequencia: String,
        ribozima: Option<u8>,
        tick: u64,
    ) -> Option<u32> {
        // Variante de variante descende do mesmo registro original.
        let mut b = self.registro(base)?;
        while b.variante {
            match b.pai.and_then(|p| self.registro(p)) {
                Some(x) => b = x,
                None => break,
            }
        }
        if b.sequencia == sequencia {
            return Some(b.id);
        }
        let pai = Some(b.id);
        if let Some(r) = self
            .registros
            .iter()
            .find(|r| r.variante && r.pai == pai && r.sequencia == sequencia)
        {
            return Some(r.id);
        }
        self.criar(cfg, pai, sequencia, ribozima, tick, true)
    }

    /// Cria um registro novo (raiz se `pai` é None). Devolve None no limite.
    fn criar(
        &mut self,
        cfg: &CfgLinhagens,
        pai: Option<u32>,
        sequencia: String,
        ribozima: Option<u8>,
        tick: u64,
        variante: bool,
    ) -> Option<u32> {
        if self.registros.len() as u32 >= cfg.maximo_registros {
            self.podar(cfg);
            if self.registros.len() as u32 >= cfg.maximo_registros {
                return None;
            }
        }
        let id = self.proximo_id;
        self.proximo_id += 1;
        let (familia, geracao) = match pai.and_then(|p| self.registro(p)) {
            Some(r) => (r.familia, r.geracao + u32::from(!variante)),
            None => (id, 0),
        };
        self.registros.push(Registro {
            id,
            pai,
            familia,
            geracao,
            sequencia,
            nascimento: tick,
            ribozima,
            vivas: 0,
            variante,
        });
        Some(id)
    }

    /// Tira os registros mais antigos sem cópias vivas e sem descendentes,
    /// até sobrar 90% do limite.
    fn podar(&mut self, cfg: &CfgLinhagens) {
        let alvo = (cfg.maximo_registros as usize) * 9 / 10;
        let mut tem_filho = std::collections::BTreeSet::new();
        for r in &self.registros {
            if let Some(p) = r.pai {
                tem_filho.insert(p);
            }
        }
        let mut sobra = self.registros.len();
        self.registros.retain(|r| {
            let sai = sobra > alvo && r.vivas == 0 && !tem_filho.contains(&r.id);
            if sai {
                sobra -= 1;
            }
            !sai
        });
    }

    /// Fecha a contagem do tick: `vivas[k]` = cópias vivas do registro k
    /// (mesma ordem de `registros`). Atualiza as famílias e a transição.
    pub fn fechar_tick(&mut self, cfg: &CfgLinhagens, vivas: &[u32], tick: u64) {
        let mut fam: std::collections::BTreeMap<u32, Familia> = std::collections::BTreeMap::new();
        for (r, &v) in self.registros.iter_mut().zip(vivas) {
            r.vivas = v;
            let f = fam.entry(r.familia).or_insert(Familia {
                raiz: r.familia,
                viva_desde: None,
                geracao_max: 0,
                vivas: 0,
                registros: 0,
                ribozimas: 0,
            });
            f.vivas += v;
            f.registros += 1;
            f.ribozimas += u32::from(r.ribozima.is_some());
            f.geracao_max = f.geracao_max.max(r.geracao);
        }
        // Continuidade: herda o início da família do tick anterior.
        for f in fam.values_mut() {
            let antes = self
                .familias
                .binary_search_by_key(&f.raiz, |g| g.raiz)
                .ok()
                .and_then(|k| self.familias[k].viva_desde);
            f.viva_desde = if f.vivas > 0 {
                antes.or(Some(tick))
            } else {
                None
            };
        }
        self.familias = fam.into_values().collect();
        if self.transicao.is_none() {
            let pronta = self.familias.iter().find(|f| {
                f.geracao_max >= cfg.geracoes_transicao
                    && f.viva_desde
                        .is_some_and(|t| tick.saturating_sub(t) >= cfg.ticks_transicao)
            });
            if let Some(f) = pronta {
                self.transicao = Some(Transicao {
                    tick,
                    familia: f.raiz,
                    geracao: f.geracao_max,
                });
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn cfg() -> CfgLinhagens {
        CfgLinhagens {
            comprimento_minimo: 6,
            fracao_minima: 0.7,
            geracoes_transicao: 3,
            ticks_transicao: 100,
            maximo_registros: 100,
            justificativa: String::new(),
        }
    }

    #[test]
    fn geracoes_e_familia_seguem_o_pai() {
        let c = cfg();
        let mut l = Linhagens::default();
        let raiz = l.registrar(&c, None, "GAAGAC".into(), None, 0).unwrap();
        let f1 = l
            .registrar(&c, Some(raiz), "GUCUUC".into(), None, 5)
            .unwrap();
        let f2 = l.registrar(&c, Some(f1), "GAAGAC".into(), None, 9).unwrap();
        assert_eq!(l.registro(f2).unwrap().geracao, 2);
        assert_eq!(l.registro(f2).unwrap().familia, raiz);
        assert_eq!(l.registro(raiz).unwrap().pai, None);
    }

    #[test]
    fn transicao_exige_geracoes_e_continuidade() {
        let c = cfg();
        let mut l = Linhagens::default();
        let mut ult = l.registrar(&c, None, "GAAGAC".into(), None, 0).unwrap();
        for g in 0..3 {
            ult = l
                .registrar(&c, Some(ult), format!("S{g}"), None, 0)
                .unwrap();
        }
        let vivas = |k: u32| vec![k; 4];
        // Vivas por 99 ticks: ainda não.
        for t in 0..100 {
            l.fechar_tick(&c, &vivas(1), t);
        }
        assert!(l.transicao.is_none());
        // Uma interrupção zera a contagem.
        l.fechar_tick(&c, &vivas(0), 100);
        for t in 101..200 {
            l.fechar_tick(&c, &vivas(1), t);
        }
        assert!(l.transicao.is_none());
        l.fechar_tick(&c, &vivas(1), 201);
        let tr = l.transicao.expect("transição");
        assert_eq!((tr.tick, tr.geracao), (201, 3));
        // Fica registrada uma vez só.
        l.fechar_tick(&c, &vivas(1), 500);
        assert_eq!(l.transicao.unwrap().tick, 201);
    }

    #[test]
    fn poda_tira_antigos_sem_copias_nem_filhos() {
        let mut c = cfg();
        c.maximo_registros = 100;
        let mut l = Linhagens::default();
        let raiz = l.registrar(&c, None, "R".into(), None, 0).unwrap();
        let filho = l.registrar(&c, Some(raiz), "F".into(), None, 0).unwrap();
        l.fechar_tick(&c, &[0, 1], 0); // o filho tem uma cópia viva
        for k in 0..200 {
            l.registrar(&c, None, format!("X{k}"), None, k);
        }
        assert!(l.registros.len() <= 100);
        // O filho está vivo e a raiz tem filho: ficam.
        assert!(l.registro(filho).is_some());
        assert!(l.registro(raiz).is_some());
        assert!(l.registros.windows(2).all(|w| w[0].id < w[1].id));
    }
}
