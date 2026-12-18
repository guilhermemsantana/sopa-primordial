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
//!
//! Ligações dirigidas (a fosfodiéster do RNA) usam vagas fixas: a vaga 0
//! aponta para o vizinho anterior (5') e a vaga 1 para o seguinte (3'). Numa
//! cadeia dirigida, `lig[a][1] == b` se e só se `lig[b][0] == a`. As outras
//! ligações preenchem a primeira vaga livre.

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

/// Vaga do vizinho anterior (5') numa cadeia dirigida.
pub const ANTERIOR: usize = 0;
/// Vaga do vizinho seguinte (3') numa cadeia dirigida.
pub const SEGUINTE: usize = 1;

/// Liga `a` (antes) a `b` (depois) numa cadeia dirigida: `a` ganha `b` como
/// seguinte e `b` ganha `a` como anterior. As duas vagas precisam estar livres.
pub fn ligar_dirigida(lig: &mut [[u32; 2]], a: usize, b: usize) {
    debug_assert_eq!(lig[a][SEGUINTE], NENHUMA);
    debug_assert_eq!(lig[b][ANTERIOR], NENHUMA);
    lig[a][SEGUINTE] = b as u32;
    lig[b][ANTERIOR] = a as u32;
}

/// Liga `a` a `b`; se dirigida, `a` vem antes.
pub fn ligar_em(lig: &mut [[u32; 2]], a: usize, b: usize, dirigida: bool) {
    if dirigida {
        ligar_dirigida(lig, a, b);
    } else {
        ligar(lig, a, b);
    }
}

/// Desfaz uma ligação dirigida sem mexer nas outras vagas.
pub fn desligar_dirigida(lig: &mut [[u32; 2]], a: usize, b: usize) {
    for (x, y) in [(a, b), (b, a)] {
        for v in lig[x].iter_mut() {
            if *v == y as u32 {
                *v = NENHUMA;
            }
        }
    }
}

/// Fita dirigida de `i`, da ponta anterior (5') à seguinte (3').
pub fn fita(lig: &[[u32; 2]], i: usize) -> Vec<usize> {
    let mut ponta = i;
    let mut passos = 0;
    while lig[ponta][ANTERIOR] != NENHUMA && passos < lig.len() {
        ponta = lig[ponta][ANTERIOR] as usize;
        passos += 1;
    }
    let mut out = vec![ponta];
    let mut atual = ponta;
    while lig[atual][SEGUINTE] != NENHUMA && out.len() <= lig.len() {
        atual = lig[atual][SEGUINTE] as usize;
        out.push(atual);
    }
    out
}

/// Garante as vagas fixas nas cadeias dirigidas (ex.: cadeias gravadas antes
/// da etapa 3, ligadas na primeira vaga livre). Uma cadeia já coerente, num
/// sentido ou no outro, fica como está; uma incoerente passa a ir da ponta de
/// menor índice para a outra. `dirigida(a, b)` diz se a ligação entre as
/// partículas `a` e `b` é dirigida.
pub fn normalizar_dirigidas(lig: &mut [[u32; 2]], dirigida: impl Fn(usize, usize) -> bool) {
    let mut visto = vec![false; lig.len()];
    for i in 0..lig.len() {
        if visto[i] || quantas(lig[i]) == 0 {
            continue;
        }
        let cadeia = molecula(lig, i);
        for &k in &cadeia {
            visto[k] = true;
        }
        if !dirigida(cadeia[0], cadeia[1]) {
            continue;
        }
        let coerente = |c: &[usize]| {
            c.windows(2)
                .all(|w| lig[w[0]][SEGUINTE] == w[1] as u32 && lig[w[1]][ANTERIOR] == w[0] as u32)
                && lig[c[0]][ANTERIOR] == NENHUMA
                && lig[c[c.len() - 1]][SEGUINTE] == NENHUMA
        };
        let ao_contrario: Vec<usize> = cadeia.iter().rev().copied().collect();
        if coerente(&cadeia) || coerente(&ao_contrario) {
            continue;
        }
        for (k, &m) in cadeia.iter().enumerate() {
            lig[m][ANTERIOR] = if k > 0 { cadeia[k - 1] as u32 } else { NENHUMA };
            lig[m][SEGUINTE] = cadeia.get(k + 1).map_or(NENHUMA, |&x| x as u32);
        }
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

    #[test]
    fn fita_dirigida_vai_de_5_para_3() {
        let mut lig = vec![[NENHUMA; 2]; 4];
        // 2 → 0 → 3 → 1
        ligar_dirigida(&mut lig, 0, 3);
        ligar_dirigida(&mut lig, 2, 0);
        ligar_dirigida(&mut lig, 3, 1);
        assert_eq!(fita(&lig, 3), vec![2, 0, 3, 1]);
        assert_eq!(lig[2][ANTERIOR], NENHUMA);
        desligar_dirigida(&mut lig, 0, 3);
        assert_eq!(fita(&lig, 0), vec![2, 0]);
        assert_eq!(fita(&lig, 1), vec![3, 1]);
        assert_eq!(lig[0], [2, NENHUMA]);
    }

    #[test]
    fn normalizar_conserta_cadeia_antiga_e_preserva_coerente() {
        let mut lig = vec![[NENHUMA; 2]; 6];
        // Antiga: 0-1-2 ligada na primeira vaga livre.
        ligar(&mut lig, 0, 1);
        ligar(&mut lig, 1, 2);
        // Coerente ao contrário: 5 → 4 → 3.
        ligar_dirigida(&mut lig, 5, 4);
        ligar_dirigida(&mut lig, 4, 3);
        normalizar_dirigidas(&mut lig, |_, _| true);
        assert_eq!(fita(&lig, 1), vec![0, 1, 2]);
        assert_eq!(fita(&lig, 3), vec![5, 4, 3]);
    }
}
