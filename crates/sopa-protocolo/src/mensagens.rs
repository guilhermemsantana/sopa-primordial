//! Mensagens JSON trocadas pelo WebSocket.

use serde::{Deserialize, Serialize};
use sopa_motor::{ConfigMundo, Evento, Regras};
use ts_rs::TS;

/// Velocidade da simulação. Muda quantos ticks rodam por segundo, nunca o dt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Velocidade {
    /// Taxa nominal (30 ticks/s).
    X1,
    /// Dez vezes a taxa nominal.
    X10,
    /// O mais rápido que a máquina conseguir.
    Maximo,
}

impl Velocidade {
    /// Ticks por segundo desejados (`None` = sem limite).
    pub fn ticks_por_segundo(self) -> Option<f64> {
        match self {
            Velocidade::X1 => Some(30.0),
            Velocidade::X10 => Some(300.0),
            Velocidade::Maximo => None,
        }
    }
}

/// Mensagens do navegador para o servidor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "tipo", rename_all = "snake_case")]
#[ts(export)]
pub enum MensagemCliente {
    Pausar,
    Continuar,
    Velocidade {
        velocidade: Velocidade,
    },
    /// Executa `ticks` ticks e pausa.
    Passo {
        ticks: u32,
    },
    SalvarSnapshot {
        rotulo: Option<String>,
    },
    /// Mudança de regra: vira um bloco na cadeia antes de ser aplicada.
    Evento {
        evento: Evento,
    },
    /// Confirma o recebimento do frame `seq` (controle de fluxo).
    Pronto {
        seq: u32,
    },
}

/// Informações fixas do mundo aberto.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoMundo {
    pub nome: String,
    pub config: ConfigMundo,
    pub versao_motor: String,
    pub ramo: String,
    /// Presente nos mundos químicos.
    pub quimica: Option<InfoQuimica>,
}

/// O que a interface precisa saber da química (fixo durante a sessão).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoQuimica {
    /// Nome da configuração (ex.: "Terra primitiva").
    pub nome: String,
    pub especies: Vec<InfoEspecie>,
    pub grupos: Vec<String>,
    pub zonas: InfoZonas,
    /// Nomes das reações, na ordem das contagens em [`Metricas`].
    pub reacoes: Vec<String>,
    /// Tipos de ligação covalente, na ordem das contagens em [`Metricas`].
    pub ligacoes: Vec<String>,
    /// Moléculas de várias partículas que podem ser injetadas.
    pub compostos: Vec<InfoComposto>,
    /// Ribozimas da configuração (na ordem dos índices usados nas métricas).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<InfoRibozima>>", optional)]
    pub ribozimas: Vec<InfoRibozima>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoRibozima {
    pub nome: String,
    pub rotulo: String,
    pub motivo: String,
    pub justificativa: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoComposto {
    pub nome: String,
    pub rotulo: String,
    pub justificativa: String,
}

/// Cadeias de um tipo de polímero (RNA, peptídeo).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MetricaPolimero {
    pub nome: String,
    /// Cadeias com 2 ou mais elos.
    pub cadeias: u32,
    /// Monômeros presos em cadeias.
    pub em_cadeias: u32,
    pub maior: u32,
    /// Cadeias longas (8+ elos) por zona.
    pub longas_por_zona: Vec<u32>,
    /// Quantas cadeias de cada comprimento (índice = comprimento; o último junta 32+).
    pub histograma: Vec<u32>,
}

/// Lipídios e seus agregados (micelas, bicamadas).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MetricaLipidios {
    pub lipidios: u32,
    /// Agregados com 5 ou mais lipídios.
    pub agregados: u32,
    pub maior: u32,
    pub fracao_agregada: f32,
    /// > 1: cabeças por fora e caudas por dentro.
    pub razao_cabeca_cauda: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoEspecie {
    pub nome: String,
    pub rotulo: String,
    pub grupo: u8,
    /// Cor RGB.
    pub cor: [u8; 3],
    pub massa: f32,
    pub carga: f32,
    /// Raio físico (unidades do mundo): tamanho da esfera no 3D.
    pub raio: f32,
    pub justificativa: String,
    /// Letra da base (A, G, C, U) se a espécie é um nucleotídeo que pareia.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub letra: Option<String>,
}

/// Mapa de zonas (grade de `colunas` x `linhas` x `camadas` células; a
/// célula (cx, cy, cz) é `(cz * linhas + cy) * colunas + cx`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoZonas {
    pub colunas: u32,
    pub linhas: u32,
    /// Camadas em z (1 em 2D).
    pub camadas: u32,
    /// Zona de cada célula (índice em `nomes`).
    pub zona: Vec<u8>,
    pub nomes: Vec<String>,
    /// Temperatura (K) de cada célula.
    pub temperatura: Vec<f32>,
    /// y da superfície da água (0 = sem atmosfera).
    pub superficie: f32,
    /// Formas da costa, para desenhar o cenário (só no modo costa).
    pub costa: Option<InfoCosta>,
}

/// Geometria da costa: praia com poças e argila à esquerda, mar e fontes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoCosta {
    pub praia_largura: f32,
    pub poca_profundidade: f32,
    pub argila_espessura: f32,
    /// Centro (x, z) de cada fonte hidrotermal, no fundo.
    pub fontes: Vec<[f32; 2]>,
    pub fonte_largura: f32,
    pub fonte_altura: f32,
}

/// Métricas da química, enviadas uma vez por segundo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Metricas {
    #[ts(type = "number")]
    pub tick: u64,
    pub vivas: u32,
    /// Por espécie.
    pub contagem: Vec<u32>,
    /// `por_zona[zona][grupo]`.
    pub por_zona: Vec<Vec<u32>>,
    pub maior_massa: f32,
    /// Contagem acumulada de cada reação.
    #[ts(type = "number[]")]
    pub reacoes: Vec<u64>,
    /// Desvio da conservação de massa (Da); fica perto de zero.
    pub erro_massa: f64,
    pub energia_total: f64,
    pub polimeros: Vec<MetricaPolimero>,
    pub lipidios: MetricaLipidios,
    /// Por tipo de ligação: [formadas, quebradas] desde o início.
    #[ts(type = "Array<[number, number]>")]
    pub ligacoes: Vec<[u64; 2]>,
    /// Pareamento de bases e cópia guiada por molde (mundos com RNA).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pareamento: Option<MetricaPareamento>,
    /// Ribozimas e linhagens de replicadores (etapa 3b).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub replicadores: Option<MetricaReplicadores>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MetricaReplicadores {
    /// Células com cada ribozima ativa agora (mesma ordem de `InfoQuimica.ribozimas`).
    pub ribozimas_ativas: Vec<u32>,
    pub registros: u32,
    pub familias_total: u32,
    /// As famílias com mais cópias vivas (até 8).
    pub familias: Vec<MetricaFamilia>,
    /// Árvore das famílias mostradas (até 200 registros, os mais recentes).
    pub arvore: Vec<NoLinhagem>,
    pub transicao: Option<InfoTransicao>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MetricaFamilia {
    pub raiz: u32,
    /// Sequência da raiz (5'→3').
    pub sequencia: String,
    pub vivas: u32,
    pub registros: u32,
    pub geracao_max: u32,
    pub ribozimas: u32,
    /// Ticks vivos sem interrupção (0 se extinta).
    #[ts(type = "number")]
    pub ticks_viva: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct NoLinhagem {
    pub id: u32,
    pub pai: Option<u32>,
    pub familia: u32,
    pub geracao: u32,
    pub sequencia: String,
    pub vivas: u32,
    pub ribozima: Option<u8>,
    #[ts(type = "number")]
    pub nascimento: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoTransicao {
    #[ts(type = "number")]
    pub tick: u64,
    pub familia: u32,
    pub geracao: u32,
}

/// Pares de bases e cópias por molde.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MetricaPareamento {
    /// Pares de bases agora.
    pub pares: u32,
    /// Desde o início.
    #[ts(type = "number")]
    pub formados: u64,
    #[ts(type = "number")]
    pub soltos: u64,
    /// Ligações feitas com um molde (cópia).
    #[ts(type = "number")]
    pub ligacoes_molde: u64,
    /// Dessas, as que juntaram duas letras em par Watson–Crick com o molde.
    #[ts(type = "number")]
    pub ligacoes_molde_corretas: u64,
}

/// Um raio que caiu (a interface mostra o clarão).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct InfoRaio {
    #[ts(type = "number")]
    pub tick: u64,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Estado dinâmico, enviado algumas vezes por segundo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Status {
    #[ts(type = "number")]
    pub tick: u64,
    /// Ticks por segundo medidos.
    pub ticks_por_segundo: f64,
    pub pausado: bool,
    pub velocidade: Velocidade,
    pub num_particulas: u32,
    pub energia_cinetica: f64,
    /// Tick do último snapshot gravado.
    #[ts(type = "number | null")]
    pub ultimo_snapshot: Option<u64>,
    /// Último raio (modo química).
    pub ultimo_raio: Option<InfoRaio>,
}

/// Mensagens do servidor para o navegador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "tipo", rename_all = "snake_case")]
#[ts(export)]
#[allow(clippy::large_enum_variant)] // mensagens são criadas raramente e logo serializadas
pub enum MensagemServidor {
    /// Enviado ao conectar e sempre que as regras mudam.
    Estado {
        mundo: InfoMundo,
        regras: Regras,
    },
    Status {
        status: Status,
    },
    Metricas {
        metricas: Metricas,
    },
    /// Resultado de um comando. `bloco` = índice do bloco gravado na cadeia.
    Resposta {
        comando: String,
        ok: bool,
        mensagem: String,
        #[ts(type = "number | null")]
        bloco: Option<u64>,
    },
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn formato_json_dos_comandos() {
        let m: MensagemCliente =
            serde_json::from_str(r#"{"tipo":"velocidade","velocidade":"x10"}"#).unwrap();
        assert_eq!(
            m,
            MensagemCliente::Velocidade {
                velocidade: Velocidade::X10
            }
        );
        let m: MensagemCliente = serde_json::from_str(
            r#"{"tipo":"evento","evento":{"tipo":"definir_interacao","a":0,"b":1,"interacao":{"forca":0.5,"raio":40}}}"#,
        )
        .unwrap();
        assert!(matches!(m, MensagemCliente::Evento { .. }));
    }
}
