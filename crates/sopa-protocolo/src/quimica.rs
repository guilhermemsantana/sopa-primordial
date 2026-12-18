//! Conversão do estado químico do motor para as mensagens da interface.

use sopa_motor::Mundo;
use sopa_motor::quimica::Quimica;
use sopa_motor::quimica::config::{ModoAmbiente, ZONAS};

use crate::mensagens::{
    InfoComposto, InfoCosta, InfoEspecie, InfoQuimica, InfoRaio, InfoZonas, MetricaLipidios,
    MetricaPareamento, MetricaPolimero, Metricas,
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
    }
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
