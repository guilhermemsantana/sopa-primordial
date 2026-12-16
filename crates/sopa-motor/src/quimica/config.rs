//! Configuração da química, lida de um arquivo TOML comentado.
//!
//! A configuração inteira é parte do estado do mundo: vai para o bloco gênese,
//! para os snapshots e para o hash. Mudar o arquivo depois não altera um
//! universo que já existe.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Arquivo completo (ex.: `config/terra-primitiva.toml`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigQuimica {
    pub nome: String,
    pub mundo: CfgMundo,
    pub fisica: CfgFisica,
    pub forcas: CfgForcas,
    pub ambiente: CfgAmbiente,
    pub energia: CfgEnergia,
    /// Moléculas contabilizadas na massa mas não simuladas como partículas
    /// (água, H2 liberado, gases e resíduos de degradação).
    #[serde(default, rename = "subproduto")]
    pub subprodutos: Vec<Subproduto>,
    #[serde(rename = "especie")]
    pub especies: Vec<Especie>,
    #[serde(rename = "reacao")]
    pub reacoes: Vec<CfgReacao>,
    #[serde(default, rename = "injecao")]
    pub injecoes: Vec<Injecao>,
    #[serde(default, rename = "escape")]
    pub escapes: Vec<Escape>,
    #[serde(default, rename = "inicial")]
    pub inicial: Vec<Inicial>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgMundo {
    pub largura: f32,
    pub altura: f32,
    pub semente: u64,
    /// Limite de partículas: injeções param ao atingi-lo.
    pub max_particulas: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgFisica {
    pub dt: f32,
    pub meia_vida_atrito: f32,
    pub fator_forca: f32,
    /// Amplitude do ruído browniano na temperatura de referência.
    pub ruido: f32,
    /// Temperatura de referência (K): taxas e ruído são dados nela.
    pub temperatura_referencia: f32,
    /// Massa (Da) que tem inércia 1. A inércia é sqrt(massa / referência).
    pub massa_referencia: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgForcas {
    /// Alcance das forças em múltiplos da soma dos raios.
    pub alcance: f32,
    pub eletrostatica: f32,
    pub hidrofobica: f32,
    pub repulsao_hidrofobica_polar: f32,
    /// Distância de contato para reagir, em múltiplos da soma dos raios.
    pub fator_contato: f32,
    /// Empurrão para cima em gases dentro da água (bolhas).
    pub empuxo_gas: f32,
    /// Empurrão para baixo em moléculas dissolvidas na atmosfera (chuva).
    pub chuva: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Zona {
    /// Atividade da água (0 = seco, 1 = água livre).
    pub agua: f32,
    /// Temperatura (K).
    pub temperatura: f32,
    /// Intensidade de UV (0 a 1) no topo da zona.
    pub uv: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "snake_case")]
pub enum ModoAmbiente {
    /// Fatia vertical de costa: atmosfera, poças, argila, oceano e fontes.
    Costa,
    /// Um ambiente só, com as propriedades da zona `uniforme` (testes e bancada).
    Uniforme,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgAmbiente {
    pub modo: ModoAmbiente,
    /// Lado da célula do mapa de ambiente e do campo de energia.
    pub celula: f32,
    /// Profundidade (y) da superfície da água. Acima dela, atmosfera.
    #[serde(default)]
    pub superficie: f32,
    /// Largura da praia (x de 0 até este valor).
    #[serde(default)]
    pub praia_largura: f32,
    #[serde(default)]
    pub poca_profundidade: f32,
    #[serde(default)]
    pub argila_espessura: f32,
    /// Centros (x) das fontes hidrotermais, no fundo.
    #[serde(default)]
    pub fontes_x: Vec<f32>,
    #[serde(default)]
    pub fonte_largura: f32,
    #[serde(default)]
    pub fonte_altura: f32,
    /// Ciclo de molhar e secar das poças (ticks).
    #[serde(default)]
    pub poca_periodo: u32,
    #[serde(default)]
    pub poca_agua_min: f32,
    /// Profundidade em que o UV cai a 1/e dentro da água.
    #[serde(default)]
    pub uv_escala_profundidade: f32,
    /// Propriedades por zona: atmosfera, poca, argila, oceano, fonte, uniforme.
    pub zonas: BTreeMap<String, Zona>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgEnergia {
    /// Chance de um raio por tick.
    pub raio_probabilidade: f32,
    /// Energia depositada por raio, repartida nas células atingidas.
    pub raio_energia: f32,
    /// Raio do clarão (unidades do mundo).
    pub raio_alcance: f32,
    /// Energia por tick que o UV deposita numa célula com UV = 1.
    pub uv_energia: f32,
    /// Energia por tick em cada célula de fonte hidrotermal.
    pub fonte_energia: f32,
    /// Fração trocada com cada vizinha por tick (0 a 0,25).
    pub difusao: f32,
    /// Fração perdida por tick.
    pub dissipacao: f32,
    /// Teto por célula.
    pub maximo: f32,
    /// Energia fixa em todas as células (só no modo uniforme; bancada).
    #[serde(default)]
    pub fixa: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Subproduto {
    pub nome: String,
    pub massa: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fase {
    /// Fica na água; na atmosfera, cai com a chuva.
    Dissolvido,
    /// Sobe na água como bolha e fica na atmosfera.
    Gas,
    /// Atravessa a superfície livremente (ex.: NH3, HCN).
    Ambos,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Especie {
    /// Identificador usado nas reações.
    pub nome: String,
    /// Nome mostrado na interface.
    pub rotulo: String,
    /// Grupo para métricas e cores: precursor, ion, intermediario, aminoacido,
    /// acucar, base, nucleosideo, nucleotideo.
    pub grupo: String,
    /// Massa molar (Da).
    pub massa: f32,
    pub carga: f32,
    /// -1 (muito polar) a 1 (muito hidrofóbico).
    pub hidrofobicidade: f32,
    /// Raio de exclusão (unidades do mundo).
    pub raio: f32,
    pub fase: Fase,
    /// Cor "#rrggbb"; sem ela, a cor vem do grupo.
    #[serde(default)]
    pub cor: Option<String>,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgReacao {
    pub nome: String,
    /// Uma espécie (decomposição, fotólise) ou duas (junção, troca).
    pub reagentes: Vec<String>,
    /// Até três partículas produzidas.
    #[serde(default)]
    pub produtos: Vec<String>,
    /// Moléculas não simuladas: positivo = liberada, negativo = consumida
    /// (ex.: `{ H2O = -1 }` numa hidrólise).
    #[serde(default)]
    pub subprodutos: BTreeMap<String, f32>,
    /// Energia de ativação (kJ/mol), usada na lei de Arrhenius.
    pub energia_ativacao: f32,
    /// Energia livre local consumida (> 0, reação endérgica) ou liberada (< 0).
    pub delta_energia: f32,
    /// Probabilidade por tick na temperatura de referência
    /// (por par em contato, ou por molécula se houver um reagente só).
    pub probabilidade: f32,
    /// Fator multiplicativo se a espécie estiver presente na célula.
    #[serde(default)]
    pub catalisadores: BTreeMap<String, f32>,
    /// Fator multiplicativo por zona.
    #[serde(default)]
    pub zonas: BTreeMap<String, f32>,
    /// Fotoquímica: a taxa é multiplicada pela intensidade local de UV.
    #[serde(default)]
    pub uv: bool,
    /// A taxa é multiplicada por (atividade da água)^expoente. Positivo: precisa
    /// de água (hidrólise). Negativo: favorecida pela secagem (condensação).
    #[serde(default)]
    pub expoente_agua: f32,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Injecao {
    pub especie: String,
    pub zona: String,
    /// Partículas esperadas por tick (pode ser < 1).
    pub taxa: f32,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Escape {
    pub especie: String,
    /// Faixa no topo do mundo (unidades) onde a molécula pode escapar.
    pub faixa_topo: f32,
    pub probabilidade: f32,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inicial {
    pub especie: String,
    pub quantidade: u32,
    /// Zona onde as moléculas começam, ou "tudo".
    pub zona: String,
}

/// Erros de configuração, com o nome do item problemático.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ErroConfig {
    #[error("TOML inválido: {0}")]
    Toml(String),
    #[error("espécie desconhecida '{0}' em {1}")]
    Especie(String, String),
    #[error("subproduto desconhecido '{0}' em {1}")]
    Subproduto(String, String),
    #[error("zona desconhecida '{0}' em {1}")]
    Zona(String, String),
    #[error("reação '{0}': {1}")]
    Reacao(String, String),
    #[error("{0}")]
    Outro(String),
}

pub const ZONAS: [&str; 6] = ["atmosfera", "poca", "argila", "oceano", "fonte", "uniforme"];

impl ConfigQuimica {
    pub fn de_toml(texto: &str) -> Result<Self, ErroConfig> {
        let c: Self = toml::from_str(texto).map_err(|e| ErroConfig::Toml(e.to_string()))?;
        c.validar()?;
        Ok(c)
    }

    pub fn indice_especie(&self, nome: &str) -> Option<u8> {
        self.especies
            .iter()
            .position(|e| e.nome == nome)
            .map(|i| i as u8)
    }

    pub fn massa_subproduto(&self, nome: &str) -> Option<f32> {
        self.subprodutos
            .iter()
            .find(|s| s.nome == nome)
            .map(|s| s.massa)
    }

    fn especie(&self, nome: &str, onde: &str) -> Result<u8, ErroConfig> {
        self.indice_especie(nome)
            .ok_or_else(|| ErroConfig::Especie(nome.into(), onde.into()))
    }

    fn zona(nome: &str, onde: &str, permitir_tudo: bool) -> Result<(), ErroConfig> {
        if ZONAS.contains(&nome) || (permitir_tudo && nome == "tudo") {
            Ok(())
        } else {
            Err(ErroConfig::Zona(nome.into(), onde.into()))
        }
    }

    /// Diferença de massa (entrada − saída) de uma reação, em Da.
    pub fn desbalanco(&self, r: &CfgReacao) -> Result<f32, ErroConfig> {
        let mut entra = 0.0f64;
        let mut sai = 0.0f64;
        for n in &r.reagentes {
            entra += self.especies[self.especie(n, &r.nome)? as usize].massa as f64;
        }
        for n in &r.produtos {
            sai += self.especies[self.especie(n, &r.nome)? as usize].massa as f64;
        }
        for (n, &q) in &r.subprodutos {
            let m = self
                .massa_subproduto(n)
                .ok_or_else(|| ErroConfig::Subproduto(n.clone(), r.nome.clone()))?;
            sai += m as f64 * q as f64;
        }
        Ok((entra - sai) as f32)
    }

    pub fn validar(&self) -> Result<(), ErroConfig> {
        let m = &self.mundo;
        if !(m.largura >= 50.0 && m.altura >= 50.0 && m.largura <= 1e5 && m.altura <= 1e5) {
            return Err(ErroConfig::Outro(
                "mundo: tamanho fora de 50..100000".into(),
            ));
        }
        if self.especies.is_empty() || self.especies.len() > 254 {
            return Err(ErroConfig::Outro("é preciso de 1 a 254 espécies".into()));
        }
        for (i, e) in self.especies.iter().enumerate() {
            if self.especies[..i].iter().any(|o| o.nome == e.nome) {
                return Err(ErroConfig::Outro(format!("espécie repetida: {}", e.nome)));
            }
            if !(e.massa > 0.0 && e.raio > 0.0 && e.raio <= 50.0) {
                return Err(ErroConfig::Outro(format!(
                    "espécie {}: massa e raio > 0",
                    e.nome
                )));
            }
            if !(-1.0..=1.0).contains(&e.hidrofobicidade) || !(-4.0..=4.0).contains(&e.carga) {
                return Err(ErroConfig::Outro(format!(
                    "espécie {}: hidrofobicidade em -1..1 e carga em -4..4",
                    e.nome
                )));
            }
        }
        for z in self.ambiente.zonas.keys() {
            Self::zona(z, "ambiente.zonas", false)?;
        }
        let exige = match self.ambiente.modo {
            ModoAmbiente::Costa => &["atmosfera", "poca", "argila", "oceano", "fonte"][..],
            ModoAmbiente::Uniforme => &["uniforme"][..],
        };
        for z in exige {
            if !self.ambiente.zonas.contains_key(*z) {
                return Err(ErroConfig::Outro(format!(
                    "ambiente.zonas.{z} é obrigatória"
                )));
            }
        }
        if self.ambiente.celula.is_nan() || self.ambiente.celula < 2.0 {
            return Err(ErroConfig::Outro("ambiente.celula >= 2".into()));
        }
        if !(0.0..=0.25).contains(&self.energia.difusao)
            || !(0.0..=1.0).contains(&self.energia.dissipacao)
        {
            return Err(ErroConfig::Outro(
                "energia: difusão 0..0,25 e dissipação 0..1".into(),
            ));
        }
        for r in &self.reacoes {
            let erro = |msg: &str| ErroConfig::Reacao(r.nome.clone(), msg.into());
            if r.reagentes.is_empty() || r.reagentes.len() > 2 {
                return Err(erro("precisa de 1 ou 2 reagentes"));
            }
            if r.produtos.len() > 3 {
                return Err(erro("no máximo 3 produtos"));
            }
            if !(0.0..=1.0).contains(&r.probabilidade) {
                return Err(erro("probabilidade fora de 0..1"));
            }
            for (c, &f) in &r.catalisadores {
                self.especie(c, &r.nome)?;
                if f.is_nan() || f <= 0.0 {
                    return Err(erro("fator de catalisador deve ser > 0"));
                }
            }
            for (z, &f) in &r.zonas {
                Self::zona(z, &r.nome, false)?;
                if f.is_nan() || f < 0.0 {
                    return Err(erro("fator de zona deve ser >= 0"));
                }
            }
            let d = self.desbalanco(r)?;
            if d.abs() > 0.05 {
                return Err(erro(&format!("massa não se conserva (sobram {d:.3} Da)")));
            }
        }
        for i in &self.injecoes {
            self.especie(&i.especie, "injecao")?;
            Self::zona(&i.zona, "injecao", false)?;
        }
        for e in &self.escapes {
            self.especie(&e.especie, "escape")?;
        }
        for i in &self.inicial {
            self.especie(&i.especie, "inicial")?;
            Self::zona(&i.zona, "inicial", true)?;
        }
        Ok(())
    }
}
