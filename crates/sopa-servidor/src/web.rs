//! HTTP + WebSocket (axum/tokio) e arquivos estáticos do frontend.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use anyhow::Result;
use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::RustEmbed;
use sopa_motor::Mundo;
use sopa_persistencia::universo::Universo;
use sopa_protocolo::mensagens::{InfoMundo, MensagemCliente, MensagemServidor};
use tokio::sync::{mpsc as tmpsc, oneshot, watch};

use crate::simulacao::{self, Comando, Saidas};

/// Frontend compilado (`web/dist`), embutido no binário em modo release.
#[derive(RustEmbed)]
#[folder = "../../web/dist"]
struct Frontend;

/// No máximo este número de frames em trânsito por cliente (controle de fluxo).
const MAX_EM_TRANSITO: u32 = 2;

#[derive(Clone)]
struct Estado {
    comandos: std::sync::mpsc::Sender<Comando>,
    saidas: Saidas,
    encerrando: watch::Receiver<bool>,
}

pub async fn servir(porta: u16, nome: String, universo: Universo, mundo: Mundo) -> Result<()> {
    let info = InfoMundo {
        nome,
        config: mundo.config.clone(),
        versao_motor: sopa_motor::VERSAO_MOTOR.to_string(),
        ramo: universo.ramo().to_string(),
        quimica: mundo.quimica.as_deref().map(sopa_protocolo::quimica::info),
    };
    let intervalo_snapshot = Duration::from_secs(universo.config.snapshots.a_cada_segundos.max(10));
    let checkpoint_a_cada_ticks = universo.config.snapshots.checkpoint_a_cada_ticks;
    let ultimo_snapshot = Arc::new(AtomicU64::new(u64::MAX));
    let (persistencia, h_persistencia) =
        crate::persistencia::iniciar(universo, ultimo_snapshot.clone());
    let saidas = Saidas {
        frame: watch::channel(None).0,
        status: watch::channel(simulacao::status_inicial(&mundo)).0,
        estado: watch::channel(simulacao::mensagem_estado(&info, &mundo)).0,
        metricas: watch::channel(None).0,
        clientes: Arc::new(AtomicUsize::new(0)),
    };
    let (comandos, h_sim) = simulacao::iniciar(simulacao::Parametros {
        mundo,
        info,
        persistencia,
        saidas: saidas.clone(),
        ultimo_snapshot,
        intervalo_snapshot,
        checkpoint_a_cada_ticks,
    });

    let (tx_encerrando, rx_encerrando) = watch::channel(false);
    let estado = Estado {
        comandos: comandos.clone(),
        saidas,
        encerrando: rx_encerrando,
    };
    let app = Router::new()
        .route("/ws", get(ws))
        .fallback(estatico)
        .with_state(estado);

    // Só aceita conexões do próprio computador.
    let endereco = SocketAddr::from(([127, 0, 0, 1], porta));
    let listener = tokio::net::TcpListener::bind(endereco).await?;
    tracing::info!("Sopa Primordial rodando em http://{endereco}  (Ctrl+C para salvar e sair)");

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            sinal_de_encerramento().await;
            tracing::info!("sinal de encerramento recebido");
            let _ = tx_encerrando.send(true);
        })
        .await?;

    // Pede à simulação que salve e pare, e espera as threads terminarem.
    tokio::task::spawn_blocking(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = comandos.send(Comando::Encerrar { pronto: tx });
        let _ = rx.recv();
        let _ = h_sim.join();
        let _ = h_persistencia.join();
    })
    .await?;
    Ok(())
}

async fn sinal_de_encerramento() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}

async fn ws(upgrade: WebSocketUpgrade, State(estado): State<Estado>) -> Response {
    upgrade.on_upgrade(move |socket| conexao(socket, estado))
}

fn json(msg: &MensagemServidor) -> Message {
    Message::Text(
        serde_json::to_string(msg)
            .expect("mensagem serializável")
            .into(),
    )
}

/// Uma conexão WebSocket. Recebe sempre o frame mais recente, nunca uma fila.
async fn conexao(mut socket: WebSocket, estado: Estado) {
    estado.saidas.clientes.fetch_add(1, Ordering::Relaxed);
    tracing::info!(
        "navegador conectado ({} no total)",
        estado.saidas.clientes.load(Ordering::Relaxed)
    );
    let mut frames = estado.saidas.frame.subscribe();
    let mut status = estado.saidas.status.subscribe();
    let mut info = estado.saidas.estado.subscribe();
    let mut metricas = estado.saidas.metricas.subscribe();
    let mut encerrando = estado.encerrando.clone();
    let (tx_resp, mut rx_resp) = tmpsc::unbounded_channel::<MensagemServidor>();
    let mut em_transito: u32 = 0;

    let inicial = info.borrow_and_update().clone();
    if socket.send(json(&inicial)).await.is_err() {
        estado.saidas.clientes.fetch_sub(1, Ordering::Relaxed);
        return;
    }
    frames.mark_changed(); // envia já o frame atual, se houver

    loop {
        let enviar = tokio::select! {
            _ = encerrando.changed() => break,
            r = frames.changed(), if em_transito < MAX_EM_TRANSITO => {
                if r.is_err() { break; }
                let f = frames.borrow_and_update().clone();
                match f {
                    Some(f) => { em_transito += 1; Message::Binary(f.bytes.clone()) }
                    None => continue,
                }
            }
            r = status.changed() => {
                if r.is_err() { break; }
                let s = status.borrow_and_update().clone();
                json(&MensagemServidor::Status { status: s })
            }
            r = metricas.changed() => {
                if r.is_err() { break; }
                let m = metricas.borrow_and_update().clone();
                match m {
                    Some(m) => json(&m),
                    None => continue,
                }
            }
            r = info.changed() => {
                if r.is_err() { break; }
                let m = info.borrow_and_update().clone();
                json(&m)
            }
            Some(r) = rx_resp.recv() => json(&r),
            msg = socket.recv() => match msg {
                Some(Ok(Message::Text(t))) => match serde_json::from_str::<MensagemCliente>(&t) {
                    Ok(MensagemCliente::Pronto { .. }) => {
                        em_transito = em_transito.saturating_sub(1);
                        continue;
                    }
                    Ok(m) => {
                        let (tx, rx) = oneshot::channel();
                        if estado.comandos.send(Comando::Cliente { msg: m, resposta: tx }).is_err() {
                            break;
                        }
                        let tx_resp = tx_resp.clone();
                        tokio::spawn(async move {
                            if let Ok(r) = rx.await {
                                let _ = tx_resp.send(r);
                            }
                        });
                        continue;
                    }
                    Err(e) => json(&MensagemServidor::Resposta {
                        comando: "?".into(),
                        ok: false,
                        mensagem: format!("mensagem inválida: {e}"),
                        bloco: None,
                    }),
                },
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => continue,
            },
        };
        if socket.send(enviar).await.is_err() {
            break;
        }
    }
    let _ = socket.send(Message::Close(None)).await;
    estado.saidas.clientes.fetch_sub(1, Ordering::Relaxed);
    tracing::info!("navegador desconectado");
}

/// Serve o frontend embutido. Rotas desconhecidas caem no `index.html`.
async fn estatico(uri: Uri) -> Response {
    let caminho = uri.path().trim_start_matches('/');
    let caminho = if caminho.is_empty() {
        "index.html"
    } else {
        caminho
    };
    if let Some(arq) = Frontend::get(caminho) {
        let mime = mime_guess::from_path(caminho).first_or_octet_stream();
        return (
            [(header::CONTENT_TYPE, mime.as_ref().to_string())],
            arq.data,
        )
            .into_response();
    }
    match Frontend::get("index.html") {
        Some(arq) => (
            [(header::CONTENT_TYPE, "text/html; charset=utf-8".to_string())],
            arq.data,
        )
            .into_response(),
        None => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
            "<h1>Sopa Primordial</h1><p>O frontend não foi compilado. \
             Rode <code>cargo run --release</code> sem <code>SOPA_PULAR_WEB</code>, \
             ou use o modo de desenvolvimento: <code>npm run dev</code> em <code>web/</code> \
             e abra http://localhost:5173.</p>",
        )
            .into_response(),
    }
}
