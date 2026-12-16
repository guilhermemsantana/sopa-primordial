//! Bancada de lipídios: ácidos graxos soltos numa caixa de água uniforme.
//! Mostra se as caudas se juntam (micelas, bicamadas) e se ficam por dentro.
//!
//! cargo run --release -p sopa-motor --example lipidios -- [lipidios] [ticks] [lado] [contas]
//!
//! `contas` = 3 (padrão: cabeça + 2 caudas) ou 2 (cabeça + 1 cauda), para comparar.

use sopa_motor::quimica::agregados;
use sopa_motor::quimica::config::{Inicial, ModoAmbiente, Zona};
use sopa_motor::{ConfigQuimica, Mundo};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(400);
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(6000);
    let lado: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(150.0);
    let contas: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(3);
    let mut c = ConfigQuimica::de_toml(include_str!("../../../config/terra-primitiva-2d.toml"))
        .expect("config");
    c.mundo.largura = lado;
    c.mundo.altura = lado;
    c.ambiente.modo = ModoAmbiente::Uniforme;
    c.ambiente.zonas.insert(
        "uniforme".into(),
        Zona {
            agua: 1.0,
            temperatura: 298.0,
            uv: 0.0,
            adsorcao: Default::default(),
        },
    );
    c.energia.fixa = Some(0.0);
    c.injecoes.clear();
    c.escapes.clear();
    c.sumidouros.clear();
    c.inicial = vec![Inicial {
        especie: "acido_graxo".into(),
        quantidade: n,
        zona: "tudo".into(),
    }];
    if contas == 2 {
        let g = c
            .compostos
            .iter_mut()
            .find(|g| g.nome == "acido_graxo")
            .unwrap();
        g.contas = vec!["carboxila".into(), "cauda_ponta".into()];
    }
    let mut m = Mundo::quimico(c).expect("mundo");
    let t0 = std::time::Instant::now();
    for t in 0..=ticks {
        if t % (ticks / 6).max(1) == 0 {
            let a = agregados::calcular(&m);
            println!(
                "tick {t:6}: {} agregados (5+), maior {}, {:.0}% dos lipídios agregados, \
                 cabeças/caudas do centro {:.2}",
                a.agregados,
                a.maior,
                100.0 * a.fracao_agregada,
                a.razao_cabeca_cauda
            );
        }
        m.passo();
    }
    println!(
        "{:.2} ms/tick",
        t0.elapsed().as_secs_f64() * 1e3 / ticks as f64
    );
}
