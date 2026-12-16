//! Thread de persistência: grava blocos e snapshots sem travar o tick.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;

use sopa_motor::{Evento, Mundo};
use sopa_persistencia::universo::Universo;
use sopa_protocolo::mensagens::MensagemServidor;
use tokio::sync::oneshot;

/// Pedidos que a thread da simulação envia para a persistência.
pub enum Pedido {
    /// Grava uma mudança de regra. A simulação espera a confirmação antes de aplicar.
    Evento {
        tick: u64,
        evento: Evento,
        resposta: mpsc::Sender<Result<u64, String>>,
    },
    /// Grava um snapshot de uma cópia do estado.
    Snapshot {
        mundo: Box<Mundo>,
        rotulo: Option<String>,
        /// Resposta para o cliente que pediu (snapshots automáticos não têm).
        cliente: Option<oneshot::Sender<MensagemServidor>>,
    },
    /// Hash do estado num tick, para conferir o determinismo no replay.
    Checkpoint { tick: u64, hash: [u8; 32] },
    /// Snapshot final + bloco de encerramento. Última mensagem.
    Encerrar {
        mundo: Box<Mundo>,
        resposta: mpsc::Sender<Result<(), String>>,
    },
}

/// Tick do último snapshot gravado (`u64::MAX` = nenhum).
pub type UltimoSnapshot = Arc<AtomicU64>;

pub fn iniciar(
    mut universo: Universo,
    ultimo: UltimoSnapshot,
) -> (mpsc::Sender<Pedido>, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel::<Pedido>();
    let handle = std::thread::Builder::new()
        .name("persistencia".into())
        .spawn(move || {
            for pedido in rx {
                match pedido {
                    Pedido::Evento {
                        tick,
                        evento,
                        resposta,
                    } => {
                        let r = universo
                            .gravar_evento(tick, &evento)
                            .map(|b| b.indice)
                            .map_err(|e| e.to_string());
                        let _ = resposta.send(r);
                    }
                    Pedido::Snapshot {
                        mundo,
                        rotulo,
                        cliente,
                    } => {
                        let r = universo.salvar_snapshot(&mundo, rotulo.as_deref());
                        match &r {
                            Ok(b) => {
                                ultimo.store(mundo.tick, Ordering::Relaxed);
                                tracing::info!(
                                    "snapshot gravado no tick {} (bloco {})",
                                    mundo.tick,
                                    b.indice
                                );
                            }
                            Err(e) => tracing::error!("falha ao gravar snapshot: {e}"),
                        }
                        if let Some(c) = cliente {
                            let _ = c.send(match r {
                                Ok(b) => MensagemServidor::Resposta {
                                    comando: "salvar_snapshot".into(),
                                    ok: true,
                                    mensagem: format!("snapshot salvo no tick {}", mundo.tick),
                                    bloco: Some(b.indice),
                                },
                                Err(e) => MensagemServidor::Resposta {
                                    comando: "salvar_snapshot".into(),
                                    ok: false,
                                    mensagem: e.to_string(),
                                    bloco: None,
                                },
                            });
                        }
                    }
                    Pedido::Checkpoint { tick, hash } => {
                        if let Err(e) = universo.gravar_checkpoint(tick, hash) {
                            tracing::error!("falha ao gravar checkpoint: {e}");
                        }
                    }
                    Pedido::Encerrar { mundo, resposta } => {
                        let r = universo.encerrar(&mundo).map_err(|e| e.to_string());
                        let _ = resposta.send(r);
                        break;
                    }
                }
            }
        })
        .expect("thread de persistência");
    (tx, handle)
}
