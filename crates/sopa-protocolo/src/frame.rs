//! Frame binário de partículas, versão 1.
//!
//! ```text
//! cabeçalho (32 bytes, little-endian)
//!   u8   magia 0x53 ('S')    u8 versão do frame    u16 flags
//!   u32  sequência do frame  u64 tick             u32 número de partículas
//!   u32  época do layout     f32 largura do mundo  f32 altura do mundo
//! corpo (colunas)
//!   u16[n] x quantizado (0..65535 sobre a largura)
//!   u16[n] y quantizado
//!   u8[n]  tipo
//!   u8[n]  energia quantizada (para brilho)
//! ligações (só com a flag FLAG_LIGACOES)
//!   u32    número de ligações m
//!   u32[2m] pares (a, b) de índices de partículas no frame
//! ```
//!
//! As partículas vão sempre na ordem de id. Quando a época do layout muda
//! (partículas nasceram ou morreram), o cliente não interpola aquele quadro.

pub const MAGIA: u8 = 0x53;
pub const VERSAO_FRAME: u8 = 1;
pub const TAM_CABECALHO: usize = 32;
/// Bytes por partícula no corpo.
pub const BYTES_POR_PARTICULA: usize = 6;
/// O frame traz a lista de ligações covalentes depois do corpo.
pub const FLAG_LIGACOES: u16 = 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cabecalho {
    pub flags: u16,
    pub seq: u32,
    pub tick: u64,
    pub n: u32,
    pub epoca: u32,
    pub largura: f32,
    pub altura: f32,
}

/// Colunas de entrada para codificar um frame.
pub struct Colunas<'a> {
    pub x: &'a [f32],
    pub y: &'a [f32],
    pub tipo: &'a [u8],
    pub energia: &'a [f32],
    /// Energia que corresponde ao brilho máximo (255).
    pub energia_max: f32,
    /// Ligações (pares de índices). Vazio = sem a seção de ligações.
    pub ligacoes: &'a [[u32; 2]],
}

#[inline(always)]
fn quantizar(v: f32, tamanho: f32) -> u16 {
    let q = (v / tamanho * 65535.0).round();
    q.clamp(0.0, 65535.0) as u16
}

/// Codifica um frame. `cab.n` é ignorado e substituído pelo tamanho das colunas.
pub fn codificar(cab: Cabecalho, c: &Colunas) -> Vec<u8> {
    let n = c.x.len();
    debug_assert!(c.y.len() == n && c.tipo.len() == n && c.energia.len() == n);
    let mut out = Vec::with_capacity(TAM_CABECALHO + n * BYTES_POR_PARTICULA);
    out.push(MAGIA);
    out.push(VERSAO_FRAME);
    let flags = if c.ligacoes.is_empty() {
        cab.flags & !FLAG_LIGACOES
    } else {
        cab.flags | FLAG_LIGACOES
    };
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&cab.seq.to_le_bytes());
    out.extend_from_slice(&cab.tick.to_le_bytes());
    out.extend_from_slice(&(n as u32).to_le_bytes());
    out.extend_from_slice(&cab.epoca.to_le_bytes());
    out.extend_from_slice(&cab.largura.to_le_bytes());
    out.extend_from_slice(&cab.altura.to_le_bytes());
    debug_assert_eq!(out.len(), TAM_CABECALHO);
    for &x in c.x {
        out.extend_from_slice(&quantizar(x, cab.largura).to_le_bytes());
    }
    for &y in c.y {
        out.extend_from_slice(&quantizar(y, cab.altura).to_le_bytes());
    }
    out.extend_from_slice(c.tipo);
    let inv = if c.energia_max > 0.0 {
        1.0 / c.energia_max
    } else {
        0.0
    };
    out.extend(
        c.energia
            .iter()
            .map(|&e| ((e * inv).clamp(0.0, 1.0) * 255.0).round() as u8),
    );
    if !c.ligacoes.is_empty() {
        out.extend_from_slice(&(c.ligacoes.len() as u32).to_le_bytes());
        for l in c.ligacoes {
            out.extend_from_slice(&l[0].to_le_bytes());
            out.extend_from_slice(&l[1].to_le_bytes());
        }
    }
    out
}

/// Frame decodificado (usado em testes e ferramentas; o navegador decodifica em TS).
#[derive(Debug, PartialEq)]
pub struct FrameDecodificado {
    pub cabecalho: Cabecalho,
    pub x: Vec<u16>,
    pub y: Vec<u16>,
    pub tipo: Vec<u8>,
    pub energia: Vec<u8>,
    pub ligacoes: Vec<[u32; 2]>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ErroFrame {
    #[error("frame curto demais")]
    Curto,
    #[error("magia ou versão desconhecida")]
    Formato,
}

pub fn decodificar(b: &[u8]) -> Result<FrameDecodificado, ErroFrame> {
    if b.len() < TAM_CABECALHO {
        return Err(ErroFrame::Curto);
    }
    if b[0] != MAGIA || b[1] != VERSAO_FRAME {
        return Err(ErroFrame::Formato);
    }
    let u16_em = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let u32_em = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let cabecalho = Cabecalho {
        flags: u16_em(2),
        seq: u32_em(4),
        tick: u64::from_le_bytes(b[8..16].try_into().unwrap()),
        n: u32_em(16),
        epoca: u32_em(20),
        largura: f32::from_le_bytes(b[24..28].try_into().unwrap()),
        altura: f32::from_le_bytes(b[28..32].try_into().unwrap()),
    };
    let n = cabecalho.n as usize;
    if b.len() < TAM_CABECALHO + n * BYTES_POR_PARTICULA {
        return Err(ErroFrame::Curto);
    }
    let mut o = TAM_CABECALHO;
    let x = (0..n).map(|i| u16_em(o + 2 * i)).collect();
    o += 2 * n;
    let y = (0..n).map(|i| u16_em(o + 2 * i)).collect();
    o += 2 * n;
    let tipo = b[o..o + n].to_vec();
    o += n;
    let energia = b[o..o + n].to_vec();
    o += n;
    let mut ligacoes = Vec::new();
    if cabecalho.flags & FLAG_LIGACOES != 0 {
        if b.len() < o + 4 {
            return Err(ErroFrame::Curto);
        }
        let m = u32_em(o) as usize;
        o += 4;
        if b.len() < o + 8 * m {
            return Err(ErroFrame::Curto);
        }
        ligacoes = (0..m)
            .map(|k| [u32_em(o + 8 * k), u32_em(o + 8 * k + 4)])
            .collect();
    }
    Ok(FrameDecodificado {
        cabecalho,
        x,
        y,
        tipo,
        energia,
        ligacoes,
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let cab = Cabecalho {
            flags: 0,
            seq: 9,
            tick: 1234,
            n: 0,
            epoca: 2,
            largura: 100.0,
            altura: 50.0,
        };
        let c = Colunas {
            x: &[0.0, 50.0, 100.0],
            y: &[0.0, 25.0, 50.0],
            tipo: &[0, 3, 7],
            energia: &[0.0, 0.5, 2.0],
            energia_max: 1.0,
            ligacoes: &[],
        };
        let bytes = codificar(cab, &c);
        assert_eq!(bytes.len(), TAM_CABECALHO + 3 * BYTES_POR_PARTICULA);
        let f = decodificar(&bytes).unwrap();
        assert_eq!(f.cabecalho, Cabecalho { n: 3, ..cab });
        assert_eq!(f.x, vec![0, 32768, 65535]);
        assert_eq!(f.y, vec![0, 32768, 65535]);
        assert_eq!(f.tipo, vec![0, 3, 7]);
        assert_eq!(f.energia, vec![0, 128, 255]);
        assert!(f.ligacoes.is_empty());
    }

    #[test]
    fn ligacoes_vao_depois_do_corpo() {
        let cab = Cabecalho {
            flags: 0,
            seq: 1,
            tick: 1,
            n: 0,
            epoca: 0,
            largura: 10.0,
            altura: 10.0,
        };
        let c = Colunas {
            x: &[1.0, 2.0, 3.0],
            y: &[1.0, 1.0, 1.0],
            tipo: &[0, 0, 0],
            energia: &[1.0, 1.0, 1.0],
            energia_max: 1.0,
            ligacoes: &[[0, 1], [1, 2]],
        };
        let bytes = codificar(cab, &c);
        assert_eq!(
            bytes.len(),
            TAM_CABECALHO + 3 * BYTES_POR_PARTICULA + 4 + 16
        );
        let f = decodificar(&bytes).unwrap();
        assert_eq!(f.cabecalho.flags & FLAG_LIGACOES, FLAG_LIGACOES);
        assert_eq!(f.ligacoes, vec![[0, 1], [1, 2]]);
        assert!(decodificar(&bytes[..bytes.len() - 4]).is_err());
    }
}
