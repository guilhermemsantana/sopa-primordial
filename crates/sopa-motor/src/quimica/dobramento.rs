//! Dobramento de uma fita de RNA sobre si mesma (algoritmo de Nussinov) e
//! reconhecimento de ribozimas por motivo.
//!
//! O dobramento é uma função pura da sequência: a mesma sequência dobra sempre
//! do mesmo jeito e tem sempre a mesma atividade. Por isso pode ser guardado
//! num cache sem entrar no estado do mundo.
//!
//! Nussinov maximiza a soma das estabilidades dos pares (Watson–Crick e G–U),
//! com laço mínimo de 3 letras. É a versão mais simples de previsão de
//! estrutura secundária: não modela energia de laços nem pseudonós, mas acha
//! grampos (haste + laço), que é o que os motivos precisam.

/// Letras: 0 = A, 1 = G, 2 = C, 3 = U (como em [`super::reacoes::LETRAS`]).
pub type Letra = u8;

/// Letras entre as duas bases de um par fechando um laço.
pub const LACO_MINIMO: usize = 3;

/// Peso de cada par no dobramento (0 = não pareia).
pub fn peso_par(a: Letra, b: Letra) -> f32 {
    match (a, b) {
        (1, 2) | (2, 1) => 3.0,
        (0, 3) | (3, 0) => 2.0,
        (1, 3) | (3, 1) => 1.0,
        _ => 0.0,
    }
}

/// Estrutura secundária: `par[i]` = índice da base pareada com `i`.
#[derive(Clone, Debug, PartialEq)]
pub struct Estrutura {
    pub par: Vec<Option<usize>>,
}

impl Estrutura {
    /// Notação de pontos e parênteses, ex.: `((((....))))`.
    pub fn pontos(&self) -> String {
        self.par
            .iter()
            .enumerate()
            .map(|(i, p)| match p {
                Some(j) if *j > i => '(',
                Some(_) => ')',
                None => '.',
            })
            .collect()
    }

    pub fn num_pares(&self) -> usize {
        self.par.iter().filter(|p| p.is_some()).count() / 2
    }

    /// Grampos: (início do laço, fim do laço exclusivo, pares seguidos na haste).
    pub fn grampos(&self) -> Vec<(usize, usize, usize)> {
        let mut out = Vec::new();
        for (i, p) in self.par.iter().enumerate() {
            let Some(j) = *p else { continue };
            if j <= i {
                continue;
            }
            // Laço sem pares dentro de (i, j).
            if (i + 1..j).any(|k| self.par[k].is_some()) {
                continue;
            }
            // Haste: pares (i-k, j+k) seguidos.
            let mut haste = 1;
            while i >= haste && j + haste < self.par.len() && self.par[i - haste] == Some(j + haste)
            {
                haste += 1;
            }
            out.push((i + 1, j, haste));
        }
        out
    }
}

/// Bases que formam a haste de algum grampo com pelo menos `haste_min` pares.
pub fn hastes(e: &Estrutura, haste_min: usize) -> Vec<bool> {
    let mut out = vec![false; e.par.len()];
    for (a, b, haste) in e.grampos() {
        if haste >= haste_min {
            for k in 0..haste {
                out[a - 1 - k] = true;
                out[b + k] = true;
            }
        }
    }
    out
}

/// Dobra a sequência (Nussinov com pesos). Determinístico: em empate, prefere
/// deixar a base livre, depois o parceiro de menor índice.
pub fn dobrar(seq: &[Letra]) -> Estrutura {
    let n = seq.len();
    let mut par = vec![None; n];
    if n < LACO_MINIMO + 2 {
        return Estrutura { par };
    }
    // m[i][j] = melhor soma em seq[i..=j].
    let mut m = vec![0.0f32; n * n];
    let idx = |i: usize, j: usize| i * n + j;
    for d in (LACO_MINIMO + 1)..n {
        for i in 0..n - d {
            let j = i + d;
            let mut melhor = m[idx(i, j - 1)]; // j livre
            for k in i..j - LACO_MINIMO {
                let w = peso_par(seq[k], seq[j]);
                if w == 0.0 {
                    continue;
                }
                let esq = if k > i { m[idx(i, k - 1)] } else { 0.0 };
                let v = esq + m[idx(k + 1, j - 1)] + w;
                if v > melhor {
                    melhor = v;
                }
            }
            m[idx(i, j)] = melhor;
        }
    }
    // Reconstrução.
    let mut pilha = vec![(0usize, n - 1)];
    while let Some((i, j)) = pilha.pop() {
        if j <= i || j - i <= LACO_MINIMO {
            continue;
        }
        if m[idx(i, j)] == m[idx(i, j - 1)] {
            pilha.push((i, j - 1));
            continue;
        }
        for k in i..j - LACO_MINIMO {
            let w = peso_par(seq[k], seq[j]);
            if w == 0.0 {
                continue;
            }
            let esq = if k > i { m[idx(i, k - 1)] } else { 0.0 };
            if esq + m[idx(k + 1, j - 1)] + w == m[idx(i, j)] {
                par[k] = Some(j);
                par[j] = Some(k);
                if k > i {
                    pilha.push((i, k - 1));
                }
                pilha.push((k + 1, j - 1));
                break;
            }
        }
    }
    Estrutura { par }
}

/// Converte "GCAU..." em letras; `None` se houver outra letra.
pub fn letras(s: &str) -> Option<Vec<Letra>> {
    s.chars()
        .map(|c| match c {
            'A' => Some(0),
            'G' => Some(1),
            'C' => Some(2),
            'U' => Some(3),
            _ => None,
        })
        .collect()
}

/// Motivo de ribozima: um grampo com haste de pelo menos `haste_min` pares
/// cujo laço contém `motivo`.
#[derive(Clone, Debug)]
pub struct Motivo {
    pub motivo: Vec<Letra>,
    pub haste_min: usize,
}

impl Motivo {
    pub fn presente(&self, seq: &[Letra], e: &Estrutura) -> bool {
        e.grampos().into_iter().any(|(a, b, haste)| {
            haste >= self.haste_min
                && seq[a..b]
                    .windows(self.motivo.len())
                    .any(|w| w == self.motivo.as_slice())
        })
    }
}

/// Primeira ribozima (na ordem da configuração) cujo motivo a fita dobrada
/// apresenta.
pub fn atividade(seq: &[Letra], motivos: &[Motivo]) -> Option<u8> {
    if motivos.is_empty() {
        return None;
    }
    let e = dobrar(seq);
    motivos
        .iter()
        .position(|m| m.presente(seq, &e))
        .map(|k| k as u8)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pontos(s: &str) -> String {
        dobrar(&letras(s).unwrap()).pontos()
    }

    #[test]
    fn grampo_classico() {
        // Haste G–C de 4 pares e laço GAAA (tetralaço GNRA).
        assert_eq!(pontos("GGGCGAAAGCCC"), "((((....))))");
    }

    #[test]
    fn laco_minimo_de_tres() {
        // GC com só duas letras no meio não pareia.
        assert_eq!(pontos("GAAC"), "....");
        assert_eq!(pontos("GAAAC"), "(...)");
    }

    #[test]
    fn dois_grampos_lado_a_lado() {
        assert_eq!(pontos("GGCAAAGCCAGGCAAAGCC"), "(((...))).(((...)))");
    }

    #[test]
    fn sem_complementaridade_nao_dobra() {
        assert_eq!(pontos("AAAAAAAAAA"), "..........");
    }

    #[test]
    fn mesma_sequencia_mesma_atividade() {
        let m = [Motivo {
            motivo: letras("GAAA").unwrap(),
            haste_min: 3,
        }];
        let s = letras("GGGCGAAAGCCC").unwrap();
        assert_eq!(atividade(&s, &m), Some(0));
        assert_eq!(atividade(&s, &m), atividade(&s.clone(), &m));
        // Mesmo laço sem haste: inativa.
        assert_eq!(atividade(&letras("AAAAGAAAAAAA").unwrap(), &m), None);
        // Haste de 2 pares: curta demais.
        let curta = letras("GCGAAAGC").unwrap();
        assert_eq!(dobrar(&curta).pontos(), "((....))");
        assert_eq!(atividade(&curta, &m), None);
    }
}
