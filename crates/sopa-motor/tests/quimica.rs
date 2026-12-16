//! Testes das regras de reação, usando o conjunto real de `config/terra-primitiva-2d.toml` (2D).
//!
//! Os testes de bancada trocam o ambiente por uma zona uniforme (água,
//! temperatura e energia fixas) e escolhem a composição inicial.

use sopa_motor::quimica::config::{Inicial, ModoAmbiente, Zona};
use sopa_motor::quimica::metricas;
use sopa_motor::{ConfigQuimica, Evento, Mundo};

const TERRA: &str = include_str!("../../../config/terra-primitiva-2d.toml");

fn terra() -> ConfigQuimica {
    ConfigQuimica::de_toml(TERRA).expect("terra-primitiva-2d.toml válido")
}

/// Bancada: ambiente uniforme, sem fontes, com a composição dada.
fn bancada(agua: f32, temperatura: f32, energia: f32, inicial: &[(&str, u32)]) -> ConfigQuimica {
    let mut c = terra();
    c.mundo.largura = 300.0;
    c.mundo.altura = 300.0;
    c.ambiente.modo = ModoAmbiente::Uniforme;
    c.ambiente.zonas.insert(
        "uniforme".into(),
        Zona {
            agua,
            temperatura,
            uv: 0.0,
            adsorcao: Default::default(),
        },
    );
    c.energia.fixa = Some(energia);
    c.injecoes.clear();
    c.escapes.clear();
    c.inicial = inicial
        .iter()
        .map(|&(e, q)| Inicial {
            especie: e.into(),
            quantidade: q,
            zona: "tudo".into(),
        })
        .collect();
    c
}

fn rodar(cfg: ConfigQuimica, ticks: u64) -> Mundo {
    let mut m = Mundo::quimico(cfg).expect("mundo");
    for _ in 0..ticks {
        m.passo();
    }
    m
}

fn contagem(m: &Mundo, especie: &str) -> u32 {
    let q = m.quimica.as_ref().unwrap();
    let t = q.config().indice_especie(especie).unwrap();
    metricas::calcular(m).unwrap().contagem[t as usize]
}

fn reacoes(m: &Mundo, nome: &str) -> u64 {
    let q = m.quimica.as_ref().unwrap();
    let r = q
        .config()
        .reacoes
        .iter()
        .position(|r| r.nome == nome)
        .unwrap();
    q.estado.contagem_reacoes[r]
}

#[test]
fn toda_reacao_conserva_massa() {
    let c = terra();
    for r in &c.reacoes {
        let d = c.desbalanco(r).unwrap();
        assert!(d.abs() < 0.05, "{}: sobram {d} Da", r.nome);
    }
}

#[test]
fn nenhuma_reacao_faz_nucleotideo_com_duas_pecas_soltas() {
    // As peças soltas de um nucleotídeo: uma base, a ribose e o fosfato.
    let c = terra();
    let grupo = |n: &str| {
        c.especies
            .iter()
            .find(|e| e.nome == n)
            .map(|e| e.grupo.clone())
            .unwrap()
    };
    let peca_solta = |n: &str| grupo(n) == "base" || n == "ribose" || n == "fosfato";
    for r in &c.reacoes {
        if r.produtos.iter().any(|p| grupo(p) == "nucleotideo") {
            let soltas = r.reagentes.iter().filter(|n| peca_solta(n)).count();
            assert!(
                soltas < r.reagentes.len(),
                "{} faz nucleotídeo só com peças soltas",
                r.nome
            );
        }
    }
}

#[test]
fn nucleotideo_so_se_forma_com_as_tres_pecas() {
    // Poça seca, morna, com energia e Mg: condições boas para condensar.
    let duas_a = rodar(
        bancada(
            0.2,
            320.0,
            50.0,
            &[("adenina", 300), ("fosfato", 300), ("Mg", 50)],
        ),
        3_000,
    );
    assert_eq!(
        contagem(&duas_a, "AMP"),
        0,
        "base + fosfato não fazem nucleotídeo"
    );
    let duas_b = rodar(
        bancada(
            0.2,
            320.0,
            50.0,
            &[("ribose", 300), ("fosfato", 300), ("Mg", 50)],
        ),
        3_000,
    );
    let nucleotideos: u32 = ["AMP", "GMP", "CMP", "UMP"]
        .iter()
        .map(|n| contagem(&duas_b, n))
        .sum();
    assert_eq!(nucleotideos, 0, "ribose + fosfato não fazem nucleotídeo");
    let tres = rodar(
        bancada(
            0.2,
            320.0,
            50.0,
            &[
                ("adenina", 300),
                ("ribose", 300),
                ("fosfato", 300),
                ("Mg", 50),
            ],
        ),
        3_000,
    );
    assert!(
        contagem(&tres, "AMP") > 0,
        "base + ribose + fosfato fazem AMP"
    );
}

#[test]
fn hidrolise_e_mais_frequente_em_agua_livre() {
    // Mesma semente, mesma composição, sem energia (nada se reconstrói).
    let molhado = rodar(bancada(1.0, 330.0, 0.0, &[("adenosina", 800)]), 1_500);
    let seco = rodar(bancada(0.2, 330.0, 0.0, &[("adenosina", 800)]), 1_500);
    let (m, s) = (
        reacoes(&molhado, "hidrolise_adenosina"),
        reacoes(&seco, "hidrolise_adenosina"),
    );
    assert!(m > 50, "deveria hidrolisar em água livre (foram {m})");
    assert!(m > 10 * s.max(1), "água livre {m} x seco {s}");
}

#[test]
fn sem_energia_nenhuma_reacao_endergica() {
    let cfg = bancada(
        0.3,
        330.0,
        0.0,
        &[
            ("CH4", 300),
            ("NH3", 300),
            ("CO2", 300),
            ("H2", 300),
            ("adenina", 200),
            ("ribose", 200),
            ("adenosina", 200),
            ("fosfato", 200),
            ("Mg", 50),
            ("formaldeido", 200),
        ],
    );
    let endergicas: Vec<String> = cfg
        .reacoes
        .iter()
        .filter(|r| r.delta_energia > 0.0)
        .map(|r| r.nome.clone())
        .collect();
    let m = rodar(cfg, 2_000);
    for nome in &endergicas {
        assert_eq!(reacoes(&m, nome), 0, "{nome} aconteceu sem energia");
    }
    let total: u64 = m
        .quimica
        .as_ref()
        .unwrap()
        .estado
        .contagem_reacoes
        .iter()
        .sum();
    assert!(total > 0, "reações exérgicas deveriam acontecer");
}

#[test]
fn massa_se_conserva_na_costa() {
    let m = rodar(terra(), 2_000);
    let mt = metricas::calcular(&m).unwrap();
    let total: u64 = mt.reacoes.iter().sum();
    assert!(
        total > 500,
        "a química deveria estar ativa ({total} reações)"
    );
    let b = &m.quimica.as_ref().unwrap().estado.balanco;
    assert!(
        mt.erro_massa.abs() < 1e-6 * b.massa_inicial + 0.05,
        "erro de massa {} Da",
        mt.erro_massa
    );
}

#[test]
fn quimica_e_deterministica_com_qualquer_numero_de_threads() {
    let rodar_em = |threads: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut m = Mundo::quimico(terra()).unwrap();
                let mut hashes = Vec::new();
                for _ in 0..1_200 {
                    if m.tick == 600 {
                        m.aplicar(&Evento::Injetar {
                            especie: "glicolaldeido".into(),
                            quantidade: 200,
                            x: 200.0,
                            y: 180.0,
                            z: 0.0,
                            raio: 40.0,
                        })
                        .unwrap();
                    }
                    m.passo();
                    if m.tick.is_multiple_of(200) {
                        hashes.push(m.hash());
                    }
                }
                hashes
            })
    };
    assert_eq!(rodar_em(1), rodar_em(8));
}
