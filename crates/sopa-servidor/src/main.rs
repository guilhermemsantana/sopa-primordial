//! # sopa-servidor
//!
//! Sobe o universo, roda a simulação continuamente numa thread própria e serve a
//! interface web em http://127.0.0.1:7878.
//!
//! ```text
//! cargo run --release                         # abre (ou cria) worlds/terra-primitiva-3d
//! cargo run --release -- --mundo terra-primitiva   # um universo 2D antigo continua abrindo
//! cargo run --release -- --mundo outro        # outro universo (química, terra-primitiva.toml)
//! cargo run --release -- --mundo seco --config config/meu.toml --semente 42
//! cargo run --release -- --mundo livre --modo-livre --particulas 50000 --paredes
//! ```

mod persistencia;
mod simulacao;
mod web;

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use sopa_motor::{Borda, ConfigMundo, ConfigQuimica, Mundo, Regras};
use sopa_persistencia::universo::Universo;

/// Opções de linha de comando.
#[derive(Debug)]
struct Opcoes {
    mundo: String,
    pasta_mundos: PathBuf,
    porta: u16,
    // Usadas só ao criar um universo novo:
    config: Option<PathBuf>,
    modo_livre: bool,
    particulas: u32,
    semente: Option<u64>,
    tipos: u8,
    paredes: bool,
    dois_d: bool,
}

const AJUDA: &str = "\
sopa-servidor: laboratório de vida artificial

USO:
  cargo run --release -- [opções]

OPÇÕES:
  --mundo NOME          universo a abrir ou criar (padrão: terra-primitiva-3d)
  --pasta-mundos DIR    onde ficam os universos (padrão: ./worlds)
  --porta N             porta HTTP local (padrão: 7878)

  Só ao criar um universo novo:
  --config ARQ.toml     química a usar (padrão: config/terra-primitiva.toml, 3D,
                        embutido no executável; a versão 2D é
                        config/terra-primitiva-2d.toml)
  --semente N           substitui a semente do arquivo de configuração

  Modo livre (o Particle Life original, sem química):
  --modo-livre          cria um universo de partículas com matriz aleatória
  --particulas N        número de partículas (padrão: 20000)
  --semente N           semente (padrão: derivada do relógio)
  --tipos N             número de tipos de partícula (padrão: 6)
  --paredes             bordas com paredes em vez de toroidais

  --2d                  mundo plano, como antes do 3D (química ou modo livre)
";

/// Configuração padrão, embutida para `cargo run --release` funcionar de qualquer pasta.
const TERRA_PRIMITIVA: &str = include_str!("../../../config/terra-primitiva.toml");
/// A mesma química na versão plana (com `--2d`).
const TERRA_PRIMITIVA_2D: &str = include_str!("../../../config/terra-primitiva-2d.toml");

fn ler_opcoes() -> Result<Opcoes> {
    let mut o = Opcoes {
        mundo: "terra-primitiva-3d".into(),
        pasta_mundos: PathBuf::from("worlds"),
        porta: 7878,
        config: None,
        modo_livre: false,
        particulas: 20_000,
        semente: None,
        tipos: 6,
        paredes: false,
        dois_d: false,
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
            "--2d" => o.dois_d = true,
            "--config" => o.config = Some(valor()?.into()),
            "--modo-livre" => o.modo_livre = true,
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

/// Cria um mundo químico a partir do TOML (o padrão vem embutido).
fn mundo_quimico(o: &Opcoes) -> Result<Mundo> {
    let texto = match &o.config {
        Some(c) => std::fs::read_to_string(c).with_context(|| format!("ler {}", c.display()))?,
        None if o.dois_d => TERRA_PRIMITIVA_2D.to_string(),
        None => TERRA_PRIMITIVA.to_string(),
    };
    let mut cfg = ConfigQuimica::de_toml(&texto).context("configuração da química")?;
    if let Some(s) = o.semente {
        cfg.mundo.semente = s;
    }
    Ok(Mundo::quimico(cfg)?)
}

/// Cria um mundo livre com densidade de referência (~30 vizinhos por partícula):
/// um quadrado em 2D, um cubo em 3D.
fn mundo_livre(o: &Opcoes) -> Result<Mundo> {
    let semente = o.semente.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
    });
    let raio = 40.0f32;
    let pi = std::f32::consts::PI;
    let lado = if o.dois_d {
        ((o.particulas as f32) * pi * raio * raio / 30.0).sqrt()
    } else {
        ((o.particulas as f32) * 4.0 / 3.0 * pi * raio * raio * raio / 30.0).cbrt()
    }
    .max(200.0)
    .round();
    let config = ConfigMundo {
        largura: lado,
        altura: lado,
        profundidade: if o.dois_d { 0.0 } else { lado },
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
        let m = if o.modo_livre {
            mundo_livre(&o)?
        } else {
            mundo_quimico(&o)?
        };
        tracing::info!(
            "criando universo '{}' em {} ({} partículas, semente {}, {}x{}{})",
            o.mundo,
            pasta.display(),
            m.num_vivas(),
            m.config.semente,
            m.config.largura,
            m.config.altura,
            if m.config.profundidade > 0.0 {
                format!("x{}", m.config.profundidade)
            } else {
                String::new()
            }
        );
        (Universo::criar(&pasta, &o.mundo, &m)?, m)
    };

    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(web::servir(o.porta, o.mundo.clone(), universo, mundo))
}
