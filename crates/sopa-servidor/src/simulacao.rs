//! Thread da simulação: dona exclusiva do `Mundo`.
//!
//! Em cada fronteira de tick ela drena a fila de comandos, grava cada mudança de
//! regra na cadeia (esperando o commit) e só então aplica, executa o tick e
//! publica o frame mais recente para quem estiver assistindo. Ela nunca espera
//! pela rede: um navegador lento só recebe menos frames.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use sopa_motor::Mundo;
use sopa_protocolo::frame;
use sopa_protocolo::mensagens::{InfoMundo, MensagemCliente, MensagemServidor, Status, Velocidade};
use tokio::sync::{oneshot, watch};

use crate::persistencia::{Pedido, UltimoSnapshot};

/// Taxa máxima de frames publicados (a tela não mostra mais que isso).
const FRAMES_POR_SEGUNDO: f64 = 60.0;
/// Intervalo entre mensagens de status.
const INTERVALO_STATUS: Duration = Duration::from_millis(250);
/// Intervalo entre métricas da química (um ponto por segundo nos gráficos).
const INTERVALO_METRICAS: Duration = Duration::from_secs(1);
/// Energia que corresponde ao brilho máximo no frame.
const ENERGIA_BRILHO_MAX: f32 = 2.0;

/// Comandos vindos dos clientes (ou do encerramento).
pub enum Comando {
    Cliente {
        msg: MensagemCliente,
        resposta: oneshot::Sender<MensagemServidor>,
    },
    Encerrar {
        pronto: mpsc::Sender<()>,
    },
}

/// Frame binário já codificado, compartilhado entre clientes.
pub struct FrameCodificado {
    pub bytes: axum::body::Bytes,
}

/// Canais de saída da simulação.
#[derive(Clone)]
pub struct Saidas {
    pub frame: watch::Sender<Option<Arc<FrameCodificado>>>,
    pub status: watch::Sender<Status>,
    pub estado: watch::Sender<Arc<MensagemServidor>>,
    /// Métricas da química (uma vez por segundo).
    pub metricas: watch::Sender<Option<Arc<MensagemServidor>>>,
    pub clientes: Arc<AtomicUsize>,
}

pub fn mensagem_estado(info: &InfoMundo, mundo: &Mundo) -> Arc<MensagemServidor> {
    Arc::new(MensagemServidor::Estado {
        mundo: info.clone(),
        regras: mundo.regras.clone(),
    })
}

pub fn status_inicial(mundo: &Mundo) -> Status {
    Status {
        tick: mundo.tick,
        ticks_por_segundo: 0.0,
        pausado: false,
        velocidade: Velocidade::X1,
        num_particulas: mundo.num_vivas() as u32,
        energia_cinetica: 0.0,
        ultimo_snapshot: None,
        ultimo_raio: None,
    }
}

struct Sim {
    mundo: Mundo,
    info: InfoMundo,
    persistencia: mpsc::Sender<Pedido>,
    saidas: Saidas,
    ultimo_snapshot: UltimoSnapshot,
    intervalo_snapshot: Duration,
    checkpoint_a_cada_ticks: u64,
    pausado: bool,
    velocidade: Velocidade,
    passos_pendentes: u32,
    seq_frame: u32,
    frame_sujo: bool,
    /// A transição para a fase 2 já foi gravada (evento e snapshot).
    transicao_gravada: bool,
}

fn resposta(
    comando: &str,
    ok: bool,
    mensagem: impl Into<String>,
    bloco: Option<u64>,
) -> MensagemServidor {
    MensagemServidor::Resposta {
        comando: comando.into(),
        ok,
        mensagem: mensagem.into(),
        bloco,
    }
}

impl Sim {
    /// Trata um comando de cliente numa fronteira de tick.
    fn tratar(&mut self, msg: MensagemCliente, resp: oneshot::Sender<MensagemServidor>) {
        let r = match msg {
            MensagemCliente::Pausar => {
                self.pausado = true;
                self.passos_pendentes = 0;
                resposta("pausar", true, "pausado", None)
            }
            MensagemCliente::Continuar => {
                self.pausado = false;
                resposta("continuar", true, "rodando", None)
            }
            MensagemCliente::Velocidade { velocidade } => {
                self.velocidade = velocidade;
                resposta("velocidade", true, "velocidade alterada", None)
            }
            MensagemCliente::Passo { ticks } => {
                self.pausado = true;
                self.passos_pendentes = self.passos_pendentes.saturating_add(ticks.max(1));
                resposta("passo", true, format!("{} tick(s)", ticks.max(1)), None)
            }
            MensagemCliente::SalvarSnapshot { rotulo } => {
                let pedido = Pedido::Snapshot {
                    mundo: Box::new(self.mundo.clone()),
                    rotulo,
                    cliente: Some(resp),
                };
                let _ = self.persistencia.send(pedido);
                return; // a persistência responde quando terminar
            }
            MensagemCliente::Evento {
                evento: sopa_motor::Evento::Marco { .. },
            } => resposta("evento", false, "marcos são gravados pelo servidor", None),
            MensagemCliente::Evento { evento } => {
                // Valida antes de gravar: a cadeia só recebe eventos aplicáveis.
                match self.mundo.regras_apos(&evento) {
                    Err(e) => resposta("evento", false, e.to_string(), None),
                    Ok(_) => {
                        let (tx, rx) = mpsc::channel();
                        let _ = self.persistencia.send(Pedido::Evento {
                            tick: self.mundo.tick,
                            evento: evento.clone(),
                            resposta: tx,
                        });
                        match rx
                            .recv()
                            .unwrap_or_else(|_| Err("persistência indisponível".into()))
                        {
                            Ok(bloco) => {
                                self.mundo.aplicar(&evento).expect("evento validado");
                                self.saidas
                                    .estado
                                    .send_replace(mensagem_estado(&self.info, &self.mundo));
                                let msg = match evento {
                                    sopa_motor::Evento::Injetar { .. } => "intervenção aplicada",
                                    _ => "regra alterada",
                                };
                                resposta("evento", true, msg, Some(bloco))
                            }
                            Err(e) => resposta("evento", false, format!("não gravado: {e}"), None),
                        }
                    }
                }
            }
            MensagemCliente::Pronto { .. } => return, // tratado na conexão
        };
        self.frame_sujo = true;
        let _ = resp.send(r);
    }

    /// Grava a transição para a fase 2 (primeira família de replicadores que
    /// persiste) como um marco na cadeia, com um snapshot rotulado.
    fn gravar_transicao(&mut self) {
        let Some(t) = transicao(&self.mundo) else {
            return;
        };
        self.transicao_gravada = true;
        let descricao = format!(
            "Fase 2: a família {} chegou à geração {} de cópias e se mantém viva há {} ticks",
            t.familia,
            t.geracao,
            self.mundo
                .quimica
                .as_ref()
                .and_then(|q| q.config().linhagens.as_ref())
                .map_or(0, |l| l.ticks_transicao)
        );
        tracing::info!("transição de fase no tick {}: {descricao}", self.mundo.tick);
        let (tx, _rx) = mpsc::channel();
        let _ = self.persistencia.send(Pedido::Evento {
            tick: self.mundo.tick,
            evento: sopa_motor::Evento::Marco {
                nome: "transicao_fase_2".into(),
                descricao,
            },
            resposta: tx,
        });
        let _ = self.persistencia.send(Pedido::Snapshot {
            mundo: Box::new(self.mundo.clone()),
            rotulo: Some("transição para a fase 2".into()),
            cliente: None,
        });
    }

    fn publicar_frame(&mut self) {
        self.seq_frame = self.seq_frame.wrapping_add(1);
        let m = &self.mundo;
        // Ligações covalentes (cada uma uma vez, pela ponta de menor índice).
        // Numa fita de RNA a ligação vai da conta 5' para a 3': quem guarda a
        // outra na vaga ANTERIOR é a ponta 3'.
        use sopa_motor::quimica::ligacoes::{ANTERIOR, NENHUMA};
        let (mut ligacoes, mut pares) = (Vec::new(), Vec::new());
        if let Some(q) = &m.quimica {
            for (i, l) in q.lig.iter().enumerate().take(m.p.len()) {
                for &j in l {
                    if j != NENHUMA && j as usize > i {
                        if l[ANTERIOR] == j {
                            ligacoes.push([j, i as u32]);
                        } else {
                            ligacoes.push([i as u32, j]);
                        }
                    }
                }
            }
            for (i, &j) in q.par.iter().enumerate().take(m.p.len()) {
                if j != NENHUMA && j as usize > i {
                    pares.push([i as u32, j]);
                }
            }
        }
        let cab = frame::Cabecalho {
            flags: 0,
            seq: self.seq_frame,
            tick: m.tick,
            n: 0,
            epoca: m.epoca_layout,
            largura: m.config.largura,
            altura: m.config.altura,
        };
        let bytes = frame::codificar(
            cab,
            &frame::Colunas {
                x: &m.p.x,
                y: &m.p.y,
                z: if m.config.profundidade > 0.0 {
                    &m.p.z
                } else {
                    &[]
                },
                profundidade: m.config.profundidade,
                tipo: &m.p.tipo,
                energia: &m.p.energia,
                // Na química toda molécula tem energia 1: brilho máximo.
                energia_max: if m.quimica.is_some() {
                    1.0
                } else {
                    ENERGIA_BRILHO_MAX
                },
                ligacoes: &ligacoes,
                pares: &pares,
            },
        );
        self.saidas
            .frame
            .send_replace(Some(Arc::new(FrameCodificado {
                bytes: bytes.into(),
            })));
        self.frame_sujo = false;
    }

    fn publicar_status(&self, tps: f64) {
        let ultimo = self.ultimo_snapshot.load(Ordering::Relaxed);
        self.saidas.status.send_replace(Status {
            tick: self.mundo.tick,
            ticks_por_segundo: tps,
            pausado: self.pausado,
            velocidade: self.velocidade,
            num_particulas: self.mundo.num_vivas() as u32,
            energia_cinetica: sopa_motor::passo::energia_cinetica(&self.mundo),
            ultimo_snapshot: (ultimo != u64::MAX).then_some(ultimo),
            ultimo_raio: sopa_protocolo::quimica::ultimo_raio(&self.mundo),
        });
    }

    fn publicar_metricas(&self) {
        if let Some(metricas) = sopa_protocolo::quimica::metricas(&self.mundo) {
            self.saidas
                .metricas
                .send_replace(Some(Arc::new(MensagemServidor::Metricas { metricas })));
        }
    }

    fn rodar(mut self, comandos: mpsc::Receiver<Comando>) {
        let mut proximo_tick = Instant::now();
        let mut ultimo_frame = Instant::now() - Duration::from_secs(1);
        let mut ultimo_status = Instant::now();
        let mut ultimo_metricas = Instant::now() - INTERVALO_METRICAS;
        let mut ultimo_snapshot = Instant::now();
        let mut janela = (Instant::now(), self.mundo.tick);
        let mut tps = 0.0;
        self.frame_sujo = true;

        loop {
            // 1. Comandos pendentes (bloqueia um pouco se não houver nada para rodar).
            let ocioso = self.pausado && self.passos_pendentes == 0;
            let primeiro = if ocioso {
                comandos.recv_timeout(Duration::from_millis(50)).ok()
            } else {
                comandos.try_recv().ok()
            };
            let mut fila: Vec<Comando> = primeiro.into_iter().collect();
            fila.extend(comandos.try_iter());
            for c in fila {
                match c {
                    Comando::Cliente { msg, resposta } => self.tratar(msg, resposta),
                    Comando::Encerrar { pronto } => {
                        tracing::info!(
                            "encerrando: salvando snapshot final no tick {}",
                            self.mundo.tick
                        );
                        let (tx, rx) = mpsc::channel();
                        let _ = self.persistencia.send(Pedido::Encerrar {
                            mundo: Box::new(self.mundo.clone()),
                            resposta: tx,
                        });
                        match rx.recv() {
                            Ok(Ok(())) => tracing::info!("universo salvo; até a próxima"),
                            Ok(Err(e)) => tracing::error!("falha ao salvar no encerramento: {e}"),
                            Err(_) => tracing::error!("persistência indisponível no encerramento"),
                        }
                        let _ = pronto.send(());
                        return;
                    }
                }
            }

            // 2. Tick (respeitando a velocidade).
            let rodar = !self.pausado || self.passos_pendentes > 0;
            if rodar {
                if let (false, Some(tps_alvo)) = (self.pausado, self.velocidade.ticks_por_segundo())
                {
                    let agora = Instant::now();
                    if proximo_tick > agora {
                        std::thread::sleep((proximo_tick - agora).min(Duration::from_millis(20)));
                        if Instant::now() < proximo_tick {
                            continue; // volta para checar comandos
                        }
                    }
                    let intervalo = Duration::from_secs_f64(1.0 / tps_alvo);
                    proximo_tick += intervalo;
                    // Se ficou muito para trás (máquina lenta), não tenta "recuperar".
                    if Instant::now() > proximo_tick + Duration::from_millis(250) {
                        proximo_tick = Instant::now();
                    }
                } else {
                    proximo_tick = Instant::now();
                }
                self.mundo.passo();
                self.frame_sujo = true;
                if !self.transicao_gravada {
                    self.gravar_transicao();
                }
                if self.checkpoint_a_cada_ticks > 0
                    && self.mundo.tick.is_multiple_of(self.checkpoint_a_cada_ticks)
                {
                    let _ = self.persistencia.send(Pedido::Checkpoint {
                        tick: self.mundo.tick,
                        hash: self.mundo.hash(),
                    });
                }
                if self.passos_pendentes > 0 {
                    self.passos_pendentes -= 1;
                }
            }

            // 3. Saídas.
            let agora = Instant::now();
            let ha_clientes = self.saidas.clientes.load(Ordering::Relaxed) > 0;
            if ha_clientes
                && self.frame_sujo
                && agora.duration_since(ultimo_frame).as_secs_f64() >= 1.0 / FRAMES_POR_SEGUNDO
            {
                self.publicar_frame();
                ultimo_frame = agora;
            }
            if agora.duration_since(ultimo_status) >= INTERVALO_STATUS {
                let dt = agora.duration_since(janela.0).as_secs_f64();
                if dt >= 1.0 {
                    tps = (self.mundo.tick - janela.1) as f64 / dt;
                    janela = (agora, self.mundo.tick);
                }
                if ha_clientes {
                    self.publicar_status(if rodar || !self.pausado { tps } else { 0.0 });
                }
                ultimo_status = agora;
            }
            if ha_clientes
                && self.mundo.quimica.is_some()
                && agora.duration_since(ultimo_metricas) >= INTERVALO_METRICAS
            {
                self.publicar_metricas();
                ultimo_metricas = agora;
            }
            if agora.duration_since(ultimo_snapshot) >= self.intervalo_snapshot {
                let _ = self.persistencia.send(Pedido::Snapshot {
                    mundo: Box::new(self.mundo.clone()),
                    rotulo: None,
                    cliente: None,
                });
                ultimo_snapshot = agora;
            }
        }
    }
}

pub struct Parametros {
    pub mundo: Mundo,
    pub info: InfoMundo,
    pub persistencia: mpsc::Sender<Pedido>,
    pub saidas: Saidas,
    pub ultimo_snapshot: UltimoSnapshot,
    pub intervalo_snapshot: Duration,
    /// 0 desliga os checkpoints de hash.
    pub checkpoint_a_cada_ticks: u64,
}

pub fn iniciar(p: Parametros) -> (mpsc::Sender<Comando>, std::thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let mut sim = Sim {
        mundo: p.mundo,
        info: p.info,
        persistencia: p.persistencia,
        saidas: p.saidas,
        ultimo_snapshot: p.ultimo_snapshot,
        intervalo_snapshot: p.intervalo_snapshot,
        checkpoint_a_cada_ticks: p.checkpoint_a_cada_ticks,
        pausado: false,
        velocidade: Velocidade::X1,
        passos_pendentes: 0,
        seq_frame: 0,
        frame_sujo: true,
        transicao_gravada: false,
    };
    sim.transicao_gravada = transicao(&sim.mundo).is_some();
    let h = std::thread::Builder::new()
        .name("simulacao".into())
        .spawn(move || sim.rodar(rx))
        .expect("thread da simulação");
    (tx, h)
}

fn transicao(m: &Mundo) -> Option<sopa_motor::quimica::linhagens::Transicao> {
    m.quimica.as_ref()?.estado.linhagens.transicao
}
