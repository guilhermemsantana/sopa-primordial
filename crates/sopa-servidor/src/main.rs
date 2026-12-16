//! # sopa-servidor
//!
//! Sobe o universo, roda a simulação continuamente numa thread própria e serve a
//! interface web em http://127.0.0.1:7878.
//!
//! ```text
//! cargo run --release                         # abre (ou cria) worlds/primeiro
//! cargo run --release -- --mundo outro        # outro universo
//! cargo run --release -- --mundo novo --particulas 50000 --semente 42 --paredes
//! ```

mod persistencia;
mod simulacao;
mod web;

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use sopa_motor::{Borda, ConfigMundo, Mundo, Regras};
use sopa_persistencia::universo::Universo;

/// Opções de linha de comando.
#[derive(Debug)]
struct Opcoes {
    mundo: String,
    pasta_mundos: PathBuf,
    porta: u16,
    // Usadas só ao criar um universo novo:
    particulas: u32,
    semente: Option<u64>,
    tipos: u8,
    paredes: bool,
}

const AJUDA: &str = "\
sopa-servidor: laboratório de vida artificial

USO:
  cargo run --release -- [opções]

OPÇÕES:
  --mundo NOME          universo a abrir ou criar (padrão: primeiro)
  --pasta-mundos DIR    onde ficam os universos (padrão: ./worlds)
  --porta N             porta HTTP local (padrão: 7878)

  Só ao criar um universo novo:
  --particulas N        número de partículas (padrão: 20000)
  --semente N           semente (padrão: derivada do relógio, e gravada na gênese)
  --tipos N             número de tipos de partícula (padrão: 6)
  --paredes             bordas com paredes em vez de toroidais
";

fn ler_opcoes() -> Result<Opcoes> {
    let mut o = Opcoes {
        mundo: "primeiro".into(),
        pasta_mundos: PathBuf::from("worlds"),
        porta: 7878,
        particulas: 20_000,
        semente: None,
        tipos: 6,
        paredes: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut valor = || {
            args.next()
                .with_context(|| format!("{a} precisa de um valor"))
        };
        match a.as_str() {
            "--mundo" => o.mundo = valor()?,
            "--pasta-mundos" => o.pasta_mundos = valor()?.into(),
            "--porta" => o.porta = valor()?.parse().context("--porta")?,
            "--particulas" => o.particulas = valor()?.parse().context("--particulas")?,
            "--semente" => o.semente = Some(valor()?.parse().context("--semente")?),
            "--tipos" => o.tipos = valor()?.parse().context("--tipos")?,
            "--paredes" => o.paredes = true,
            "-h" | "--help" | "--ajuda" => {
                print!("{AJUDA}");
                std::process::exit(0);
            }
            outro => bail!("opção desconhecida: {outro}\n\n{AJUDA}"),
        }
    }
    if o.mundo.is_empty() || o.mundo.contains(['/', '\\', '.']) {
        bail!("nome de mundo inválido: use só letras, números, - e _");
    }
    Ok(o)
}

/// Cria um mundo novo com densidade de referência (~30 vizinhos por partícula).
fn mundo_inicial(o: &Opcoes) -> Result<Mundo> {
    let semente = o.semente.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
    });
    let raio = 40.0f32;
    let lado = ((o.particulas as f32) * std::f32::consts::PI * raio * raio / 30.0)
        .sqrt()
        .max(200.0);
    let config = ConfigMundo {
        largura: lado.round(),
        altura: lado.round(),
        borda: if o.paredes {
            Borda::Paredes
        } else {
            Borda::Toroidal
        },
        semente,
    };
    Ok(Mundo::novo(
        config,
        Regras::aleatorias(semente, o.tipos, raio),
        o.particulas,
    )?)
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,tower_http=warn".into()),
        )
        .with_target(false)
        .init();
    let o = ler_opcoes()?;
    let pasta = o.pasta_mundos.join(&o.mundo);

    let (universo, mundo) = if Universo::existe(&pasta) {
        let (u, m, r) = Universo::abrir(&pasta)?;
        match (r.encerramento_limpo, r.snapshot_tick) {
            (true, _) => tracing::info!("universo '{}' retomado no tick {}", o.mundo, r.tick),
            (false, Some(t)) => tracing::warn!(
                "o último encerramento não foi limpo: retomado do snapshot do tick {t} \
                 + {} evento(s) reaplicado(s), agora no tick {}",
                r.eventos_reaplicados,
                r.tick
            ),
            (false, None) => {
                tracing::warn!("nenhum snapshot legível: universo recriado a partir da gênese")
            }
        }
        if r.divergencias.is_empty() {
            if r.checkpoints_conferidos > 0 {
                tracing::info!(
                    "replay conferido contra {} checkpoint(s) de hash: determinístico",
                    r.checkpoints_conferidos
                );
            }
        } else {
            tracing::error!(
                "DIVERGÊNCIA de determinismo no replay nos ticks {:?}: o motor mudou ou há um bug",
                r.divergencias
            );
        }
        (u, m)
    } else {
        let m = mundo_inicial(&o)?;
        tracing::info!(
            "criando universo '{}' em {} ({} partículas, semente {}, {}x{})",
            o.mundo,
            pasta.display(),
            m.p.len(),
            m.config.semente,
            m.config.largura,
            m.config.altura
        );
        (Universo::criar(&pasta, &o.mundo, &m)?, m)
    };

    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(web::servir(o.porta, o.mundo.clone(), universo, mundo))
}
