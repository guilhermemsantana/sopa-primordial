//! Configuração da química, lida de um arquivo TOML comentado.
//!
//! A configuração inteira é parte do estado do mundo: vai para o bloco gênese,
//! para os snapshots e para o hash. Mudar o arquivo depois não altera um
//! universo que já existe.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

// Campos novos são omitidos quando vazios: assim o JSON (e o hash) de mundos
// criados antes deles não muda.
fn e_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn e_zero_u8(v: &u8) -> bool {
    *v == 0
}

fn e_zero_f32(v: &f32) -> bool {
    *v == 0.0
}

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
    /// Ligações covalentes entre partículas (polímeros e lipídios).
    #[serde(default, rename = "ligacao", skip_serializing_if = "Vec::is_empty")]
    pub ligacoes: Vec<CfgLigacao>,
    /// Moléculas feitas de várias partículas ligadas em cadeia (ex.: ácido graxo).
    #[serde(default, rename = "composto", skip_serializing_if = "Vec::is_empty")]
    pub compostos: Vec<Composto>,
    #[serde(default, rename = "injecao")]
    pub injecoes: Vec<Injecao>,
    #[serde(default, rename = "escape")]
    pub escapes: Vec<Escape>,
    /// Remoção lenta de moléculas inteiras numa zona (adsorção, sedimentação).
    #[serde(default, rename = "sumidouro", skip_serializing_if = "Vec::is_empty")]
    pub sumidouros: Vec<Sumidouro>,
    #[serde(default, rename = "inicial")]
    pub inicial: Vec<Inicial>,
    /// Pareamento de bases entre nucleotídeos e cópia por molde (etapa 3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pareamento: Option<CfgPareamento>,
    /// Ribozimas: fitas de RNA que, dobradas com um motivo, catalisam (etapa 3b).
    #[serde(default, rename = "ribozima", skip_serializing_if = "Vec::is_empty")]
    pub ribozimas: Vec<CfgRibozima>,
    /// Registro de linhagens (quem copiou quem) e critério da transição de fase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linhagens: Option<CfgLinhagens>,
}

/// O que uma ribozima faz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Atividade {
    /// Acelera a ligação guiada por molde (cópia) na sua célula.
    Ligase,
    /// Acelera a formação de ligações `ligacao` (peptídicas) na sua célula.
    PeptidilTransferase,
}

/// Ribozima reconhecida por motivo: a fita dobrada (Nussinov) precisa ter um
/// grampo com haste de pelo menos `haste_min` pares e o `motivo` no laço.
/// A atividade é função só da sequência.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgRibozima {
    pub nome: String,
    pub rotulo: String,
    pub atividade: Atividade,
    /// Letras (A, G, C, U) que o laço precisa conter.
    pub motivo: String,
    pub haste_min: u32,
    /// Multiplica a chance da reação catalisada na célula da ribozima.
    pub fator: f32,
    /// Tipo de ligação catalisado (a dirigida do RNA para a ligase).
    pub ligacao: String,
    pub justificativa: String,
}

/// Linhagens: cada fita copiada de um molde ganha um registro com o pai.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgLinhagens {
    /// Fitas mais curtas não são registradas.
    pub comprimento_minimo: u32,
    /// Fração das letras que precisa ter vindo do mesmo molde para a fita
    /// contar como cópia dele.
    pub fracao_minima: f32,
    /// Transição para a fase 2: uma família com esta geração de cópias...
    pub geracoes_transicao: u32,
    /// ...e cópias vivas sem interrupção por estes ticks.
    pub ticks_transicao: u64,
    /// Limite de registros guardados (os mais antigos sem cópias vivas saem).
    pub maximo_registros: u32,
    pub justificativa: String,
}

fn falso(v: &bool) -> bool {
    !*v
}

/// Pareamento de bases (A–U, G–C, G–U) entre nucleotídeos.
///
/// Um par é uma ligação fraca, separada das duas covalentes: cada nucleotídeo
/// tem uma vaga de pareamento. Pares se formam no contato, soltam com o calor
/// e seguram monômeros alinhados a um molde, onde a ligação dirigida fica
/// muito mais provável (cópia por molde).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgPareamento {
    /// Letra de cada espécie que pareia (ex.: `{ AMP = "A", UMP = "U" }`).
    pub bases: BTreeMap<String, String>,
    /// Estabilidade de cada par de letras (`"GC"`, `"AU"`, `"GU"`; a ordem
    /// das letras não importa). Pares ausentes valem `outros`.
    pub estabilidade: BTreeMap<String, f32>,
    pub outros: f32,
    /// Chance de formar o par por tick de contato, para o par mais estável;
    /// os outros pares escalam com a estabilidade relativa.
    pub probabilidade: f32,
    /// Chance base de soltar por tick, multiplicada por exp(−estabilidade)
    /// e por Arrhenius na temperatura local.
    pub quebra: f32,
    pub energia_ativacao: f32,
    /// Estabilidade extra por vizinho do molde também pareado (empilhamento).
    pub empilhamento: f32,
    /// Estabilidade extra quando estas espécies estão na célula (ex.: Mg²⁺).
    #[serde(default)]
    pub estabilizadores: BTreeMap<String, f32>,
    /// Constante da mola do par.
    pub mola: f32,
    /// Kelvin a mais nas poças quando secas (o sol aquece a poça rasa).
    #[serde(default)]
    pub aquecimento_secagem: f32,
    /// Multiplica a chance da ligação dirigida entre dois monômeros pareados
    /// em posições vizinhas de um molde.
    pub fator_molde: f32,
    /// Competição com o dobramento: as bases da haste de um grampo da própria
    /// fita não pareiam com outras moléculas enquanto o grampo não derrete.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grampo: Option<CfgGrampo>,
    /// Multiplica a hidrólise de ligações com as duas bases numa hélice
    /// (pareadas com outra fita ou na haste de um grampo). 1 = sem proteção.
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub protecao_helice: f32,
    /// Comprimento máximo da fita mais curta numa ligação por molde (0 = sem
    /// limite). A cópia sem enzima cresce por monômeros e oligos curtos
    /// ativados; duas fitas longas raramente se alinham ponta com ponta.
    #[serde(default, skip_serializing_if = "e_zero_u32")]
    pub extensao_molde: u32,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgGrampo {
    /// Pares seguidos para a haste contar como grampo.
    pub haste_min: u32,
    /// Acima desta temperatura (K) o grampo derrete e as bases ficam livres.
    pub fusao: f32,
}

fn zero_f32(v: &f32) -> bool {
    *v == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgMundo {
    pub largura: f32,
    pub altura: f32,
    /// Profundidade (eixo z). Ausente ou 0 = mundo 2D.
    #[serde(default, skip_serializing_if = "zero_f32")]
    pub profundidade: f32,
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
    /// Multiplica a probabilidade de toda reação entre duas moléculas (e de
    /// formar ligação). Em 3D, com a mesma distância média entre moléculas, cada
    /// uma encosta em menos vizinhas por tick que em 2D; este fator compensa.
    #[serde(default = "um", skip_serializing_if = "e_um")]
    pub encontros: f32,
}

fn um() -> f32 {
    1.0
}

fn e_um(v: &f32) -> bool {
    *v == 1.0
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
    /// Adsorção por grupo de espécies (0 a 0,99): fração da mobilidade que a
    /// molécula perde presa à superfície mineral. Moléculas presas se
    /// acumulam na zona.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub adsorcao: BTreeMap<String, f32>,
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
    /// Centros (z) das fontes, em 3D (um por fonte; ausente = no meio da profundidade).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fontes_z: Vec<f32>,
    /// Só em 3D: força que prende à superfície da argila (o fundo das poças)
    /// as moléculas que a argila adsorve. Elas passam a andar sobre um plano,
    /// como na montmorilonita real. 0 = desligado.
    #[serde(default, skip_serializing_if = "e_zero_f32")]
    pub argila_superficie: f32,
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
    /// Máximo de ligações covalentes (0 = não se liga; 2 = elo de cadeia).
    #[serde(default, skip_serializing_if = "e_zero_u8")]
    pub valencia: u8,
    /// Rigidez angular quando tem duas ligações: empurra as vizinhas para a
    /// cadeia ficar reta (0 = flexível).
    #[serde(default, skip_serializing_if = "e_zero_f32")]
    pub rigidez: f32,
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

/// Taxa de um processo (formação ou quebra de ligação), com as mesmas regras
/// de uma reação: Arrhenius, zonas, UV, água, catalisadores e energia.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgTaxa {
    pub probabilidade: f32,
    pub energia_ativacao: f32,
    #[serde(default)]
    pub delta_energia: f32,
    #[serde(default)]
    pub catalisadores: BTreeMap<String, f32>,
    #[serde(default)]
    pub zonas: BTreeMap<String, f32>,
    #[serde(default)]
    pub uv: bool,
    #[serde(default)]
    pub expoente_agua: f32,
    pub justificativa: String,
}

/// Tipo de ligação covalente. Qualquer par de espécies da lista pode se ligar,
/// se as duas tiverem valência livre e não forem da mesma molécula.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CfgLigacao {
    pub nome: String,
    pub especies: Vec<String>,
    /// Liberados ao formar (ex.: `{ H2O = 1 }` numa condensação) e consumidos
    /// na quebra.
    #[serde(default)]
    pub subprodutos: BTreeMap<String, f32>,
    /// Constante da mola que mantém as duas partículas encostadas.
    pub mola: f32,
    /// Ligação com sentido (5'→3' no RNA): liga a ponta "seguinte" livre de
    /// uma partícula à ponta "anterior" livre da outra.
    #[serde(default, skip_serializing_if = "falso")]
    pub dirigida: bool,
    /// Sem `formacao`, a ligação só existe em compostos que já nascem prontos.
    #[serde(default)]
    pub formacao: Option<CfgTaxa>,
    pub quebra: CfgTaxa,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Composto {
    pub nome: String,
    pub rotulo: String,
    /// Espécies das partículas, em ordem; cada uma se liga à seguinte.
    pub contas: Vec<String>,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sumidouro {
    /// Espécie de uma das partículas; a molécula inteira sai.
    pub especie: String,
    pub zona: String,
    /// Chance por tick, por partícula dessa espécie.
    pub probabilidade: f32,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Injecao {
    /// Espécie ou composto.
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
    /// Espécie ou composto.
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

    /// Espécies de uma molécula pelo nome: uma espécie (uma partícula) ou um
    /// composto (várias partículas ligadas em cadeia).
    pub fn molde(&self, nome: &str) -> Option<Vec<u8>> {
        if let Some(i) = self.indice_especie(nome) {
            return Some(vec![i]);
        }
        let c = self.compostos.iter().find(|c| c.nome == nome)?;
        c.contas.iter().map(|n| self.indice_especie(n)).collect()
    }

    /// Índice do tipo de ligação entre duas espécies, se houver.
    pub fn ligacao_entre(&self, a: &str, b: &str) -> Option<usize> {
        self.ligacoes
            .iter()
            .position(|l| l.especies.iter().any(|e| e == a) && l.especies.iter().any(|e| e == b))
    }

    /// Massa (Da) dos subprodutos de uma ligação (liberados ao formar).
    pub fn massa_ligacao(&self, l: &CfgLigacao) -> f64 {
        l.subprodutos
            .iter()
            .map(|(n, &q)| self.massa_subproduto(n).unwrap_or(0.0) as f64 * q as f64)
            .sum()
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

    fn molde_ou_erro(&self, nome: &str, onde: &str) -> Result<Vec<u8>, ErroConfig> {
        self.molde(nome)
            .ok_or_else(|| ErroConfig::Especie(nome.into(), onde.into()))
    }

    fn validar_taxa(&self, t: &CfgTaxa, onde: &str) -> Result<(), ErroConfig> {
        let erro = |msg: &str| ErroConfig::Reacao(onde.into(), msg.into());
        if !(0.0..=1.0).contains(&t.probabilidade) {
            return Err(erro("probabilidade fora de 0..1"));
        }
        for (c, &f) in &t.catalisadores {
            self.especie(c, onde)?;
            if f.is_nan() || f <= 0.0 {
                return Err(erro("fator de catalisador deve ser > 0"));
            }
        }
        for (z, &f) in &t.zonas {
            Self::zona(z, onde, false)?;
            if f.is_nan() || f < 0.0 {
                return Err(erro("fator de zona deve ser >= 0"));
            }
        }
        Ok(())
    }

    fn validar_pareamento(&self, pa: &CfgPareamento) -> Result<(), ErroConfig> {
        let erro = |msg: String| ErroConfig::Outro(format!("pareamento: {msg}"));
        if pa.bases.is_empty() {
            return Err(erro("sem bases".into()));
        }
        let mut tipo_lig = None;
        for (e, letra) in &pa.bases {
            let i = self.especie(e, "pareamento")?;
            if !matches!(letra.as_str(), "A" | "G" | "C" | "U") {
                return Err(erro(format!("{e}: letra {letra} (use A, G, C ou U)")));
            }
            if self.especies[i as usize].valencia == 0 {
                return Err(erro(format!("{e} precisa de valência para formar cadeias")));
            }
            let k = self.ligacao_entre(e, e);
            if k.is_none() || (tipo_lig.is_some() && tipo_lig != k) {
                return Err(erro(format!(
                    "{e}: todas as bases precisam do mesmo tipo de ligação"
                )));
            }
            tipo_lig = k;
        }
        if !self.ligacoes[tipo_lig.expect("ao menos uma base")].dirigida {
            return Err(erro("a ligação das bases precisa ser dirigida".into()));
        }
        for (par, &v) in &pa.estabilidade {
            let ok = par.len() == 2 && par.chars().all(|c| "AGCU".contains(c));
            if !ok || !(0.0..=20.0).contains(&v) {
                return Err(erro(format!("estabilidade {par}: par de letras, 0..20")));
            }
        }
        for e in pa.estabilizadores.keys() {
            self.especie(e, "pareamento")?;
        }
        let faixa = |v: f32, a: f32, b: f32| v.is_finite() && (a..=b).contains(&v);
        if !(faixa(pa.outros, 0.0, 20.0)
            && faixa(pa.probabilidade, 0.0, 1.0)
            && faixa(pa.quebra, 0.0, 1.0)
            && faixa(pa.energia_ativacao, 0.0, 300.0)
            && faixa(pa.empilhamento, 0.0, 10.0)
            && pa.estabilizadores.values().all(|&v| faixa(v, 0.0, 10.0))
            && faixa(pa.mola, 0.0, 200.0)
            && faixa(pa.aquecimento_secagem, 0.0, 100.0)
            && faixa(pa.fator_molde, 1.0, 1e6)
            && faixa(pa.protecao_helice, 0.0, 1.0)
            && pa.extensao_molde <= 1000
            && pa
                .grampo
                .as_ref()
                .is_none_or(|g| (2..=20).contains(&g.haste_min) && faixa(g.fusao, 200.0, 500.0)))
        {
            return Err(erro("valor fora da faixa".into()));
        }
        Ok(())
    }

    fn validar_ribozimas(&self) -> Result<(), ErroConfig> {
        if (!self.ribozimas.is_empty() || self.linhagens.is_some()) && self.pareamento.is_none() {
            return Err(ErroConfig::Outro(
                "ribozimas e linhagens precisam da seção [pareamento]".into(),
            ));
        }
        for r in &self.ribozimas {
            let erro = |msg: &str| ErroConfig::Outro(format!("ribozima {}: {msg}", r.nome));
            if r.motivo.is_empty() || !r.motivo.chars().all(|c| "AGCU".contains(c)) {
                return Err(erro("motivo com letras A, G, C, U"));
            }
            if !(2..=20).contains(&r.haste_min) {
                return Err(erro("haste_min 2..20"));
            }
            if !(r.fator.is_finite() && (1.0..=1e4).contains(&r.fator)) {
                return Err(erro("fator 1..10000"));
            }
            let Some(k) = self.ligacoes.iter().position(|l| l.nome == r.ligacao) else {
                return Err(erro("ligação desconhecida"));
            };
            if r.atividade == Atividade::Ligase && !self.ligacoes[k].dirigida {
                return Err(erro("a ligase age na ligação dirigida do RNA"));
            }
        }
        if let Some(l) = &self.linhagens {
            let ok = (2..=1000).contains(&l.comprimento_minimo)
                && l.fracao_minima > 0.0
                && l.fracao_minima <= 1.0
                && (1..=1000).contains(&l.geracoes_transicao)
                && (100..=100_000_000).contains(&l.maximo_registros);
            if !ok {
                return Err(ErroConfig::Outro("linhagens: valor fora da faixa".into()));
            }
        }
        Ok(())
    }

    fn validar_ligacoes(&self) -> Result<(), ErroConfig> {
        for l in &self.ligacoes {
            let erro = |msg: &str| ErroConfig::Reacao(l.nome.clone(), msg.into());
            if l.especies.is_empty() {
                return Err(erro("lista de espécies vazia"));
            }
            for e in &l.especies {
                let i = self.especie(e, &l.nome)?;
                if self.especies[i as usize].valencia == 0 {
                    return Err(erro(&format!("{e} tem valência 0")));
                }
            }
            for n in l.subprodutos.keys() {
                if self.massa_subproduto(n).is_none() {
                    return Err(ErroConfig::Subproduto(n.clone(), l.nome.clone()));
                }
            }
            if !(l.mola.is_finite() && l.mola > 0.0 && l.mola <= 200.0) {
                return Err(erro("mola em 0..200"));
            }
            if let Some(f) = &l.formacao {
                self.validar_taxa(f, &l.nome)?;
            }
            self.validar_taxa(&l.quebra, &l.nome)?;
        }
        // Cada par de espécies tem no máximo um tipo de ligação.
        for (k, l) in self.ligacoes.iter().enumerate() {
            for a in &l.especies {
                for b in &l.especies {
                    if self.ligacao_entre(a, b) != Some(k) {
                        return Err(ErroConfig::Reacao(
                            l.nome.clone(),
                            format!("o par {a}-{b} já tem outro tipo de ligação"),
                        ));
                    }
                }
            }
        }
        for c in &self.compostos {
            if self.indice_especie(&c.nome).is_some()
                || self.compostos.iter().filter(|o| o.nome == c.nome).count() > 1
            {
                return Err(ErroConfig::Outro(format!(
                    "composto com nome repetido: {}",
                    c.nome
                )));
            }
            if c.contas.len() < 2 || c.contas.len() > 32 {
                return Err(ErroConfig::Outro(format!(
                    "composto {}: 2 a 32 contas",
                    c.nome
                )));
            }
            for (k, e) in c.contas.iter().enumerate() {
                let i = self.especie(e, &c.nome)? as usize;
                let precisa = if k == 0 || k + 1 == c.contas.len() {
                    1
                } else {
                    2
                };
                if self.especies[i].valencia < precisa {
                    return Err(ErroConfig::Outro(format!(
                        "composto {}: {e} precisa de valência {precisa}",
                        c.nome
                    )));
                }
                if k > 0 && self.ligacao_entre(&c.contas[k - 1], e).is_none() {
                    return Err(ErroConfig::Outro(format!(
                        "composto {}: não há ligação entre {} e {e}",
                        c.nome,
                        c.contas[k - 1]
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn validar(&self) -> Result<(), ErroConfig> {
        let m = &self.mundo;
        if !(m.largura >= 50.0 && m.altura >= 50.0 && m.largura <= 1e5 && m.altura <= 1e5) {
            return Err(ErroConfig::Outro(
                "mundo: tamanho fora de 50..100000".into(),
            ));
        }
        if !(m.profundidade == 0.0 || (50.0..=1e5).contains(&m.profundidade)) {
            return Err(ErroConfig::Outro(
                "mundo: profundidade 0 (2D) ou 50..100000".into(),
            ));
        }
        let a = &self.ambiente;
        if a.argila_superficie != 0.0
            && (m.profundidade == 0.0 || !(0.0..=100.0).contains(&a.argila_superficie))
        {
            return Err(ErroConfig::Outro(
                "ambiente.argila_superficie: só em 3D, entre 0 e 100".into(),
            ));
        }
        if !a.fontes_z.is_empty() && (a.fontes_z.len() != a.fontes_x.len() || m.profundidade == 0.0)
        {
            return Err(ErroConfig::Outro(
                "ambiente.fontes_z: só em 3D, um valor por fonte de fontes_x".into(),
            ));
        }
        if let Some(pa) = &self.pareamento {
            self.validar_pareamento(pa)?;
        }
        self.validar_ribozimas()?;
        if !(0.01..=100.0).contains(&self.fisica.encontros) {
            return Err(ErroConfig::Outro("fisica.encontros: 0,01..100".into()));
        }
        if m.profundidade > 0.0 && self.energia.difusao > 1.0 / 6.0 {
            return Err(ErroConfig::Outro(
                "energia.difusao: em 3D, no máximo 1/6 (seis vizinhas)".into(),
            ));
        }
        if self.especies.is_empty() || self.especies.len() > 254 {
            return Err(ErroConfig::Outro("é preciso de 1 a 254 espécies".into()));
        }
        for (i, e) in self.especies.iter().enumerate() {
            if self.especies[..i].iter().any(|o| o.nome == e.nome) {
                return Err(ErroConfig::Outro(format!("espécie repetida: {}", e.nome)));
            }
            if e.valencia > 2 || !(0.0..=50.0).contains(&e.rigidez) {
                return Err(ErroConfig::Outro(format!(
                    "espécie {}: valência 0..2 (só cadeias lineares) e rigidez 0..50",
                    e.nome
                )));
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
        for (z, props) in &self.ambiente.zonas {
            Self::zona(z, "ambiente.zonas", false)?;
            if props.adsorcao.values().any(|a| !(0.0..=0.99).contains(a)) {
                return Err(ErroConfig::Outro(format!(
                    "ambiente.zonas.{z}.adsorcao: valores em 0..0,99"
                )));
            }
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
        self.validar_ligacoes()?;
        for i in &self.injecoes {
            self.molde_ou_erro(&i.especie, "injecao")?;
            Self::zona(&i.zona, "injecao", false)?;
        }
        for s in &self.sumidouros {
            self.especie(&s.especie, "sumidouro")?;
            Self::zona(&s.zona, "sumidouro", false)?;
            if !(0.0..=1.0).contains(&s.probabilidade) {
                return Err(ErroConfig::Outro("sumidouro: probabilidade 0..1".into()));
            }
        }
        for e in &self.escapes {
            self.especie(&e.especie, "escape")?;
        }
        for i in &self.inicial {
            self.molde_ou_erro(&i.especie, "inicial")?;
            Self::zona(&i.zona, "inicial", true)?;
        }
        Ok(())
    }
}
