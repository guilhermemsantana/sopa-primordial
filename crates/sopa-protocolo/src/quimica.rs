//! Conversão do estado químico do motor para as mensagens da interface.

use sopa_motor::Mundo;
use sopa_motor::quimica::Quimica;
use sopa_motor::quimica::config::{ModoAmbiente, ZONAS};

use crate::mensagens::{
    InfoComposto, InfoCosta, InfoEspecie, InfoQuimica, InfoRaio, InfoRibozima, InfoTransicao,
    InfoZonas, MetricaFamilia, MetricaLipidios, MetricaPareamento, MetricaPolimero,
    MetricaReplicadores, Metricas, NoLinhagem,
};

/// Cor-base de cada grupo (RGB). Espécies do mesmo grupo variam o brilho.
fn cor_grupo(grupo: &str) -> [f32; 3] {
    match grupo {
        // Precursores e íons são a maioria: tons apagados para os produtos aparecerem.
        "precursor" => [0.26, 0.32, 0.44],
        "ion" => [0.42, 0.40, 0.46],
        "intermediario" => [0.62, 0.48, 0.85],
        "aminoacido" => [1.00, 0.60, 0.20],
        "acucar" => [0.95, 0.88, 0.30],
        "base" => [0.25, 0.85, 0.95],
        "nucleosideo" => [0.30, 0.90, 0.60],
        "nucleotideo" => [1.00, 0.35, 0.55],
        "lipidio" => [0.92, 0.86, 0.62],
        _ => [0.70, 0.70, 0.70],
    }
}

fn cor_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

pub fn info(q: &Quimica) -> InfoQuimica {
    let cfg = q.config();
    let tab = &q.tab;
    // Posição de cada espécie dentro do seu grupo, para variar o brilho.
    let mut vistos = vec![0u32; tab.grupos.len()];
    let especies = cfg
        .especies
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let g = tab.grupo[i];
            let k = vistos[g as usize];
            vistos[g as usize] += 1;
            let cor = e.cor.as_deref().and_then(cor_hex).unwrap_or_else(|| {
                let base = cor_grupo(&e.grupo);
                // Alterna claro/escuro: 1.0, 0.75, 1.15, 0.6, ...
                let f = [1.0, 0.72, 1.18, 0.58, 0.88, 1.3][k as usize % 6];
                base.map(|c| ((c * f).min(1.0) * 255.0) as u8)
            });
            InfoEspecie {
                nome: e.nome.clone(),
                rotulo: e.rotulo.clone(),
                grupo: g,
                cor,
                massa: e.massa,
                carga: e.carga,
                raio: e.raio,
                justificativa: e.justificativa.clone(),
                letra: cfg
                    .pareamento
                    .as_ref()
                    .and_then(|pa| pa.bases.get(&e.nome).cloned()),
            }
        })
        .collect();
    InfoQuimica {
        nome: cfg.nome.clone(),
        especies,
        grupos: tab.grupos.clone(),
        zonas: InfoZonas {
            colunas: q.amb.colunas,
            linhas: q.amb.linhas,
            camadas: q.amb.camadas,
            zona: q.amb.zona.clone(),
            nomes: ZONAS.iter().map(|z| z.to_string()).collect(),
            temperatura: q.amb.temperatura.clone(),
            superficie: q.amb.superficie,
            costa: match cfg.ambiente.modo {
                ModoAmbiente::Costa => {
                    let a = &cfg.ambiente;
                    let meio = cfg.mundo.profundidade * 0.5;
                    Some(InfoCosta {
                        praia_largura: a.praia_largura,
                        poca_profundidade: a.poca_profundidade,
                        argila_espessura: a.argila_espessura,
                        fontes: a
                            .fontes_x
                            .iter()
                            .enumerate()
                            .map(|(k, &x)| [x, a.fontes_z.get(k).copied().unwrap_or(meio)])
                            .collect(),
                        fonte_largura: a.fonte_largura,
                        fonte_altura: a.fonte_altura,
                    })
                }
                ModoAmbiente::Uniforme => None,
            },
        },
        reacoes: cfg.reacoes.iter().map(|r| r.nome.clone()).collect(),
        ligacoes: cfg.ligacoes.iter().map(|l| l.nome.clone()).collect(),
        compostos: cfg
            .compostos
            .iter()
            .map(|c| InfoComposto {
                nome: c.nome.clone(),
                rotulo: c.rotulo.clone(),
                justificativa: c.justificativa.clone(),
            })
            .collect(),
        ribozimas: cfg
            .ribozimas
            .iter()
            .map(|r| InfoRibozima {
                nome: r.nome.clone(),
                rotulo: r.rotulo.clone(),
                motivo: r.motivo.clone(),
                justificativa: r.justificativa.clone(),
            })
            .collect(),
    }
}

/// Ribozimas ativas, famílias com mais cópias vivas e a árvore delas.
fn replicadores(m: &Mundo) -> Option<MetricaReplicadores> {
    use std::collections::BTreeSet;
    let q = m.quimica.as_ref()?;
    if q.tab.motivos.is_empty() && q.config().linhagens.is_none() {
        return None;
    }
    let nc = q.tab.num_celulas;
    let ribozimas_ativas = (0..q.tab.motivos.len())
        .map(|z| {
            q.tab.contagem_ribo[z * nc..(z + 1) * nc]
                .iter()
                .filter(|&&v| v > 0)
                .count() as u32
        })
        .collect();
    let lin = &q.estado.linhagens;
    let mut fams: Vec<_> = lin.familias.iter().collect();
    fams.sort_by_key(|f| {
        (
            std::cmp::Reverse(f.vivas),
            std::cmp::Reverse(f.geracao_max),
            std::cmp::Reverse(f.registros),
            f.raiz,
        )
    });
    fams.truncate(8);
    let familias = fams
        .iter()
        .map(|f| MetricaFamilia {
            raiz: f.raiz,
            sequencia: lin
                .registro(f.raiz)
                .map(|r| r.sequencia.clone())
                .unwrap_or_default(),
            vivas: f.vivas,
            registros: f.registros,
            geracao_max: f.geracao_max,
            ribozimas: f.ribozimas,
            ticks_viva: f.viva_desde.map_or(0, |t| m.tick.saturating_sub(t)),
        })
        .collect();
    // Árvore das 3 primeiras famílias: até 200 registros, os mais recentes,
    // sempre com os ancestrais de quem aparece.
    let mostrar: BTreeSet<u32> = fams.iter().take(3).map(|f| f.raiz).collect();
    let mut ids: BTreeSet<u32> = BTreeSet::new();
    for r in lin.registros.iter().rev() {
        if ids.len() >= 200 {
            break;
        }
        if !mostrar.contains(&r.familia) {
            continue;
        }
        let mut atual = Some(r.id);
        while let Some(id) = atual {
            if !ids.insert(id) {
                break;
            }
            atual = lin.registro(id).and_then(|x| x.pai);
        }
    }
    let arvore = ids
        .iter()
        .filter_map(|&id| lin.registro(id))
        .map(|r| NoLinhagem {
            id: r.id,
            pai: r.pai,
            familia: r.familia,
            geracao: r.geracao,
            sequencia: r.sequencia.clone(),
            vivas: r.vivas,
            ribozima: r.ribozima,
            nascimento: r.nascimento,
        })
        .collect();
    Some(MetricaReplicadores {
        ribozimas_ativas,
        registros: lin.registros.len() as u32,
        familias_total: lin.familias.len() as u32,
        familias,
        arvore,
        transicao: lin.transicao.map(|t| InfoTransicao {
            tick: t.tick,
            familia: t.familia,
            geracao: t.geracao,
        }),
    })
}

pub fn metricas(m: &Mundo) -> Option<Metricas> {
    let mt = sopa_motor::quimica::metricas::calcular(m)?;
    Some(Metricas {
        tick: mt.tick,
        vivas: mt.vivas,
        contagem: mt.contagem,
        por_zona: mt.por_zona,
        maior_massa: mt.maior_massa,
        reacoes: mt.reacoes,
        erro_massa: mt.erro_massa,
        energia_total: mt.energia_total,
        polimeros: mt
            .polimeros
            .into_iter()
            .map(|p| MetricaPolimero {
                nome: p.nome,
                cadeias: p.cadeias,
                em_cadeias: p.em_cadeias,
                maior: p.maior,
                longas_por_zona: p.longas_por_zona,
                histograma: p.histograma,
            })
            .collect(),
        lipidios: MetricaLipidios {
            lipidios: mt.lipidios.lipidios,
            agregados: mt.lipidios.agregados,
            maior: mt.lipidios.maior,
            fracao_agregada: mt.lipidios.fracao_agregada,
            razao_cabeca_cauda: mt.lipidios.razao_cabeca_cauda,
        },
        ligacoes: mt.ligacoes,
        replicadores: replicadores(m),
        pareamento: m.quimica.as_ref().and_then(|q| {
            q.tab.par.as_ref()?;
            let c = &q.estado.pareamento;
            Some(MetricaPareamento {
                pares: q.par.iter().filter(|&&v| v != u32::MAX).count() as u32 / 2,
                formados: c.formados,
                soltos: c.soltos,
                ligacoes_molde: c.ligacoes_molde,
                ligacoes_molde_corretas: c.ligacoes_molde_corretas,
            })
        }),
    })
}

pub fn ultimo_raio(m: &Mundo) -> Option<InfoRaio> {
    let r = m.quimica.as_ref()?.estado.ultimo_raio?;
    Some(InfoRaio {
        tick: r.tick,
        x: r.x,
        y: r.y,
        z: r.z,
    })
}
