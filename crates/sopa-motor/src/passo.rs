//! Um tick da simulação.
//!
//! ## Regras de determinismo seguidas aqui
//!
//! 1. Cada partícula acumula só a própria força, percorrendo os vizinhos em ordem
//!    fixa (célula vizinha em ordem crescente, índice crescente dentro da célula).
//!    Não há soma de floats entre threads.
//! 2. Ruído vem de um gerador por contador: função pura de (semente, tick, id, canal).
//! 3. Somas globais usam blocos de tamanho fixo ([`TAM_BLOCO`]), somados em ordem.
//! 4. Funções transcendentais via `libm` (Rust puro); nada de `mul_add`/fast-math.
//! 5. Nenhum `HashMap`/`HashSet` (bloqueado pelo `clippy.toml` do crate).

use rayon::prelude::*;

use crate::mundo::Mundo;
use crate::rng;

/// Tamanho fixo dos blocos de redução (independe do número de threads).
pub const TAM_BLOCO: usize = 4096;

/// Curva de força no estilo Particle Life.
///
/// `q` = distância / raio (0..1). Abaixo de `nucleo`, repulsão universal que
/// impede sobreposição; entre `nucleo` e 1, um "triângulo" com pico `forca`.
#[inline(always)]
pub fn curva(q: f32, forca: f32, nucleo: f32) -> f32 {
    if q < nucleo {
        q / nucleo - 1.0
    } else if q < 1.0 {
        forca * (1.0 - (2.0 * q - 1.0 - nucleo).abs() / (1.0 - nucleo))
    } else {
        0.0
    }
}

pub fn passo(m: &mut Mundo) {
    let n = m.p.len();
    let espaco = m.espaco();
    let raio_max = m.regras.raio_maximo();

    // 1. Grid espacial.
    m.grid.reconstruir(&espaco, raio_max, &m.p.x, &m.p.y);

    // 2. Forças: cada partícula calcula só a sua.
    m.fx.resize(n, 0.0);
    m.fy.resize(n, 0.0);
    {
        let p = &m.p;
        let grid = &m.grid;
        let regras = &m.regras;
        let nucleo = regras.fisica.raio_nucleo;
        m.fx.par_iter_mut()
            .zip(m.fy.par_iter_mut())
            .enumerate()
            .for_each(|(i, (fx_i, fy_i))| {
                let (xi, yi, ti) = (p.x[i], p.y[i], p.tipo[i]);
                let (mut fx, mut fy) = (0.0f32, 0.0f32);
                for &c in grid.vizinhas(grid.celula_de[i]) {
                    for &j in grid.na_celula(c) {
                        let j = j as usize;
                        if j == i {
                            continue;
                        }
                        let (dx, dy) = espaco.vetor(xi, yi, p.x[j], p.y[j]);
                        let d2 = dx * dx + dy * dy;
                        let inter = regras.interacao(ti, p.tipo[j]);
                        let r = inter.raio;
                        if d2 >= r * r || d2 == 0.0 {
                            continue;
                        }
                        let d = d2.sqrt();
                        let f = curva(d / r, inter.forca, nucleo) * r;
                        fx += dx / d * f;
                        fy += dy / d * f;
                    }
                }
                *fx_i = fx;
                *fy_i = fy;
            });
    }

    // 3. Integração (Euler semi-implícito) + ruído browniano + bordas.
    let fis = &m.regras.fisica;
    let dt = fis.dt;
    let atrito = libm::powf(0.5, dt / fis.meia_vida_atrito);
    let fator = fis.fator_forca;
    let amplitude = fis.temperatura * dt.sqrt();
    let semente = m.config.semente;
    let tick = m.tick;
    let (largura, altura) = (espaco.largura, espaco.altura);
    let fx = &m.fx;
    let fy = &m.fy;
    let p = &mut m.p;
    (
        p.x.par_iter_mut(),
        p.y.par_iter_mut(),
        p.vx.par_iter_mut(),
        p.vy.par_iter_mut(),
        p.idade.par_iter_mut(),
        p.id.par_iter(),
        p.massa.par_iter(),
        fx.par_iter(),
        fy.par_iter(),
    )
        .into_par_iter()
        .for_each(|(x, y, vx, vy, idade, &id, &massa, &fx, &fy)| {
            let inv_m = 1.0 / massa;
            let mut nvx = *vx * atrito + fx * fator * inv_m * dt;
            let mut nvy = *vy * atrito + fy * fator * inv_m * dt;
            if amplitude > 0.0 {
                let (gx, gy) =
                    rng::gaussianas(rng::contador(semente, tick, id, rng::canal::BROWNIANO));
                nvx += amplitude * gx * inv_m;
                nvy += amplitude * gy * inv_m;
            }
            let (px, nvx) = espaco.aplicar_borda(*x + nvx * dt, nvx, largura);
            let (py, nvy) = espaco.aplicar_borda(*y + nvy * dt, nvy, altura);
            *x = px;
            *y = py;
            *vx = nvx;
            *vy = nvy;
            *idade = idade.saturating_add(1);
        });

    m.tick += 1;
}

/// Soma determinística: blocos de tamanho fixo somados em paralelo, depois em ordem.
pub fn soma_deterministica(valores: &[f32]) -> f64 {
    let parciais: Vec<f64> = valores
        .par_chunks(TAM_BLOCO)
        .map(|bloco| bloco.iter().map(|&v| v as f64).sum::<f64>())
        .collect();
    parciais.iter().sum()
}

/// Energia cinética total (½ m v²), calculada de forma determinística.
pub fn energia_cinetica(m: &Mundo) -> f64 {
    let p = &m.p;
    let por_particula: Vec<f32> = (0..p.len())
        .into_par_iter()
        .map(|i| 0.5 * p.massa[i] * (p.vx[i] * p.vx[i] + p.vy[i] * p.vy[i]))
        .collect();
    soma_deterministica(&por_particula)
}

#[cfg(test)]
mod testes {
    use super::curva;

    #[test]
    fn curva_tem_nucleo_repulsivo() {
        assert!(curva(0.0, 1.0, 0.3) < 0.0);
        assert!(curva(0.65, 1.0, 0.3) > 0.99);
        assert_eq!(curva(1.0, 1.0, 0.3), 0.0);
        assert!(curva(0.65, -1.0, 0.3) < -0.99);
    }
}
