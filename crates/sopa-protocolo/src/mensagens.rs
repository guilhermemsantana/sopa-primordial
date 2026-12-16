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
}

/// Mensagens do servidor para o navegador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "tipo", rename_all = "snake_case")]
#[ts(export)]
pub enum MensagemServidor {
    /// Enviado ao conectar e sempre que as regras mudam.
    Estado {
        mundo: InfoMundo,
        regras: Regras,
    },
    Status {
        status: Status,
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
