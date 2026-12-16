//! Ligações covalentes entre partículas.
//!
//! Cada partícula guarda até duas ligações (`[u32; 2]`, índices no vetor de
//! partículas; [`NENHUMA`] = vaga livre). Com valência no máximo 2, toda
//! molécula é uma cadeia linear: RNA, peptídeo ou ácido graxo. A sequência de
//! uma cadeia é a ordem das partículas ao longo das ligações.
//!
//! Invariantes:
//! - a ligação é simétrica: se `a` aponta para `b`, `b` aponta para `a`;
//! - partícula morta não tem ligações;
//! - não há ciclos (a formação recusa ligar as duas pontas da mesma cadeia).

/// Vaga de ligação livre.
pub const NENHUMA: u32 = u32::MAX;

/// Quantas ligações a partícula tem.
#[inline(always)]
pub fn quantas(l: [u32; 2]) -> u8 {
    (l[0] != NENHUMA) as u8 + (l[1] != NENHUMA) as u8
}

/// Se `a` está ligada a `b`.
#[inline(always)]
pub fn ligadas(lig: &[[u32; 2]], a: usize, b: usize) -> bool {
    lig[a][0] == b as u32 || lig[a][1] == b as u32
}

/// Liga `a` e `b` (as duas precisam ter vaga livre).
pub fn ligar(lig: &mut [[u32; 2]], a: usize, b: usize) {
    for (x, y) in [(a, b), (b, a)] {
        let v = &mut lig[x];
        if v[0] == NENHUMA {
            v[0] = y as u32;
        } else {
            debug_assert_eq!(v[1], NENHUMA);
            v[1] = y as u32;
        }
    }
}

/// Desfaz a ligação entre `a` e `b`.
pub fn desligar(lig: &mut [[u32; 2]], a: usize, b: usize) {
    for (x, y) in [(a, b), (b, a)] {
        let v = &mut lig[x];
        if v[0] == y as u32 {
            v[0] = v[1];
        }
        v[1] = NENHUMA;
        debug_assert!(v[0] != y as u32);
    }
}

/// Partículas da molécula de `i`, em ordem ao longo da cadeia, começando
/// pela ponta de menor índice.
pub fn molecula(lig: &[[u32; 2]], i: usize) -> Vec<usize> {
    // Anda até uma ponta.
    let (mut ponta, mut veio) = (i, NENHUMA as usize);
    loop {
        let l = lig[ponta];
        let prox = if l[0] != NENHUMA && l[0] as usize != veio {
            l[0]
        } else if l[1] != NENHUMA && l[1] as usize != veio {
            l[1]
        } else {
            break;
        };
        veio = ponta;
        ponta = prox as usize;
        if ponta == i {
            break; // ciclo (não deveria existir): para aqui
        }
    }
    let mut cadeia = vec![ponta];
    let (mut atual, mut veio) = (ponta, NENHUMA as usize);
    loop {
        let l = lig[atual];
        let prox = if l[0] != NENHUMA && l[0] as usize != veio {
            l[0]
        } else if l[1] != NENHUMA && l[1] as usize != veio {
            l[1]
        } else {
            break;
        };
        veio = atual;
        atual = prox as usize;
        if atual == ponta {
            break;
        }
        cadeia.push(atual);
    }
    // Ordem canônica: começa pela ponta de menor índice.
    if cadeia.len() > 1 && cadeia[cadeia.len() - 1] < cadeia[0] {
        cadeia.reverse();
    }
    cadeia
}

/// Se `a` e `b` estão na mesma molécula.
pub fn mesma_molecula(lig: &[[u32; 2]], a: usize, b: usize) -> bool {
    quantas(lig[a]) > 0 && quantas(lig[b]) > 0 && molecula(lig, a).contains(&b)
}

/// Reaponta as ligações depois de uma compactação: `novo[i]` é o índice novo
/// da partícula `i` (só as vivas importam).
pub fn reindexar(lig: &mut Vec<[u32; 2]>, manter: &[bool], novo: &[u32]) {
    let mut k = 0;
    lig.retain(|_| {
        let m = manter[k];
        k += 1;
        m
    });
    for v in lig.iter_mut() {
        for x in v.iter_mut() {
            if *x != NENHUMA {
                *x = novo[*x as usize];
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cadeia_liga_desliga_e_percorre() {
        let mut lig = vec![[NENHUMA; 2]; 5];
        ligar(&mut lig, 0, 1);
        ligar(&mut lig, 1, 2);
        ligar(&mut lig, 3, 2);
        assert_eq!(molecula(&lig, 1), vec![0, 1, 2, 3]);
        assert_eq!(molecula(&lig, 3), vec![0, 1, 2, 3]);
        assert!(mesma_molecula(&lig, 0, 3));
        assert!(!mesma_molecula(&lig, 0, 4));
        desligar(&mut lig, 1, 2);
        assert_eq!(molecula(&lig, 0), vec![0, 1]);
        assert_eq!(molecula(&lig, 3), vec![2, 3]);
        assert_eq!(quantas(lig[1]), 1);
        assert_eq!(quantas(lig[2]), 1);
    }
}
