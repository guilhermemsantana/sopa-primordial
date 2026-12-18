//! Roda a química sem interface e imprime contagens por grupo e zona.
//!
//! ```sh
//! cargo run --release -p sopa-motor --example quimica -- config/terra-primitiva.toml 18000 1000   (3D; a versão 2D é terra-primitiva-2d.toml)
//! ```
//!
//! Intervenção opcional (como o botão Injetar), por variável de ambiente:
//! `INJETAR=especie,quantidade,x,y,raio,tick[,z]` (ex.: `INJETAR=CMP,300,200,280,60,1000`;
//! em 3D, uma poça: `INJETAR=ribozima_ligase,300,100,85,40,1000,250`).

use std::time::Instant;

use sopa_motor::quimica::config::ZONAS;
use sopa_motor::quimica::metricas;
use sopa_motor::{ConfigQuimica, Mundo};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let caminho = args
        .get(1)
        .map(String::as_str)
        .unwrap_or("config/terra-primitiva.toml");
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(18_000);
    let a_cada: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1_000);
    let texto = std::fs::read_to_string(caminho).expect("ler configuração");
    let cfg = ConfigQuimica::de_toml(&texto).unwrap_or_else(|e| panic!("{e}"));
    let nomes: Vec<String> = cfg.especies.iter().map(|e| e.nome.clone()).collect();
    let nomes_reacoes: Vec<String> = cfg.reacoes.iter().map(|r| r.nome.clone()).collect();
    let mut m = Mundo::quimico(cfg).expect("mundo");
    let grupos = m.quimica.as_ref().unwrap().tab.grupos.clone();
    println!("{} partículas, grupos: {:?}", m.num_vivas(), grupos);
    let inicio = Instant::now();
    let mut ultimo = Instant::now();
    let injetar: Option<(String, u32, f32, f32, f32, u64, f32)> =
        std::env::var("INJETAR").ok().map(|v| {
            let c: Vec<&str> = v.split(',').collect();
            (
                c[0].to_string(),
                c[1].parse().unwrap(),
                c[2].parse().unwrap(),
                c[3].parse().unwrap(),
                c[4].parse().unwrap(),
                c[5].parse().unwrap(),
                c.get(6).map_or(0.0, |z| z.parse().unwrap()),
            )
        });
    while m.tick < ticks {
        if let Some((e, q, x, y, r, t, z)) = &injetar
            && m.tick == *t
        {
            m.aplicar(&sopa_motor::Evento::Injetar {
                especie: e.clone(),
                quantidade: *q,
                x: *x,
                y: *y,
                z: *z,
                raio: *r,
            })
            .expect("injetar");
            println!("(intervenção: {q} {e} em ({x}, {y}) no tick {t})");
        }
        m.passo();
        if m.tick.is_multiple_of(a_cada) {
            let ms = ultimo.elapsed().as_secs_f64() * 1000.0 / a_cada as f64;
            ultimo = Instant::now();
            let mt = metricas::calcular(&m).unwrap();
            println!(
                "\n== tick {} | vivas {} | {:.2} ms/tick | maior {:.0} Da | erro de massa {:.3e} | energia {:.0}",
                m.tick, mt.vivas, ms, mt.maior_massa, mt.erro_massa, mt.energia_total
            );
            for pol in &mt.polimeros {
                println!(
                    "  {}: {} cadeias, {} elos presos, maior {}, longas ({}+) por zona {:?}, hist {:?}",
                    pol.nome,
                    pol.cadeias,
                    pol.em_cadeias,
                    pol.maior,
                    metricas::LONGA,
                    pol.longas_por_zona,
                    &pol.histograma[2..12]
                );
            }
            println!(
                "  lipídios {}: {} agregados, maior {}, {:.0}% agregados | ligações {:?}",
                mt.lipidios.lipidios,
                mt.lipidios.agregados,
                mt.lipidios.maior,
                100.0 * mt.lipidios.fracao_agregada,
                mt.ligacoes
            );
            {
                let q = m.quimica.as_ref().unwrap();
                let mut soma = vec![(0.0f64, 0u32); ZONAS.len()];
                for (c, &e) in q.energia.iter().enumerate() {
                    let z = q.amb.zona[c] as usize;
                    soma[z].0 += e as f64;
                    soma[z].1 += 1;
                }
                let s: Vec<String> = soma
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.1 > 0)
                    .map(|(z, v)| format!("{} {:.2}", ZONAS[z], v.0 / v.1 as f64))
                    .collect();
                println!("  energia média por célula: {}", s.join(", "));
            }
            {
                // Mundo de RNA: pares de bases por zona e cópias por molde.
                let q = m.quimica.as_ref().unwrap();
                if q.tab.par.is_some() {
                    let mut por_zona = vec![0u32; ZONAS.len()];
                    for (i, &j) in q.par.iter().enumerate() {
                        if j != sopa_motor::quimica::ligacoes::NENHUMA && (j as usize) > i {
                            let c = q.amb.celula(m.p.x[i], m.p.y[i], m.p.z[i]);
                            por_zona[q.amb.zona[c] as usize] += 1;
                        }
                    }
                    let cp = &q.estado.pareamento;
                    let pz: Vec<String> = por_zona
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| **v > 0)
                        .map(|(z, v)| format!("{} {v}", ZONAS[z]))
                        .collect();
                    let lin = &q.estado.linhagens;
                    let nc = q.tab.num_celulas;
                    let ativas: Vec<usize> = (0..q.tab.motivos.len())
                        .map(|z| {
                            q.tab.contagem_ribo[z * nc..(z + 1) * nc]
                                .iter()
                                .filter(|&&v| v > 0)
                                .count()
                        })
                        .collect();
                    let melhor = lin.familias.iter().max_by_key(|f| (f.vivas, f.geracao_max));
                    let mais_velha = lin
                        .familias
                        .iter()
                        .filter(|f| f.vivas > 0)
                        .max_by_key(|f| (f.geracao_max, f.vivas));
                    println!(
                        "  replicadores: ribozimas ativas {ativas:?} | {} registros, {} famílias | mais cópias {:?} | geração mais alta viva {:?} | transição {:?}",
                        lin.registros.len(),
                        lin.familias.len(),
                        melhor.map(|f| (f.raiz, f.vivas, f.geracao_max, f.viva_desde)),
                        mais_velha.map(|f| (f.raiz, f.vivas, f.geracao_max, f.viva_desde)),
                        lin.transicao
                    );
                    println!(
                        "  RNA: pares agora [{}] | formados {} soltos {} | cópias por molde {} ({} certas)",
                        pz.join(", "),
                        cp.formados,
                        cp.soltos,
                        cp.ligacoes_molde,
                        cp.ligacoes_molde_corretas
                    );
                }
            }
            for (z, linha) in mt.por_zona.iter().enumerate() {
                if linha.iter().all(|&v| v == 0) {
                    continue;
                }
                let s: Vec<String> = grupos
                    .iter()
                    .zip(linha)
                    .filter(|(_, v)| **v > 0)
                    .map(|(g, v)| format!("{g} {v}"))
                    .collect();
                println!("  {:<10} {}", ZONAS[z], s.join(", "));
            }
            let s: Vec<String> = nomes
                .iter()
                .zip(&mt.contagem)
                .filter(|(_, v)| **v > 0)
                .map(|(n, v)| format!("{n} {v}"))
                .collect();
            println!("  espécies: {}", s.join(", "));
            let r: Vec<String> = nomes_reacoes
                .iter()
                .zip(&mt.reacoes)
                .filter(|(_, v)| **v > 0)
                .map(|(n, v)| format!("{n} {v}"))
                .collect();
            println!("  reações: {}", r.join(", "));
        }
    }
    println!("\ntotal {:.1} s", inicio.elapsed().as_secs_f64());
}
