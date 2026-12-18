/**
 * Decodificação do frame binário v1 (ver `crates/sopa-protocolo/src/frame.rs`).
 *
 * As colunas viram views sobre o mesmo ArrayBuffer, sem cópia: os bytes vão
 * direto para os buffers de instâncias do WebGL.
 */

export const MAGIA = 0x53;
export const VERSAO_FRAME = 1;
export const TAM_CABECALHO = 32;
/** O frame traz a lista de ligações covalentes depois do corpo. */
export const FLAG_LIGACOES = 1;
/** Mundo 3D: o frame traz a profundidade e a coluna z depois do corpo. */
export const FLAG_3D = 2;
/** O frame traz os pares de bases depois das ligações. */
export const FLAG_PARES = 4;

export interface Frame {
  seq: number;
  tick: number;
  n: number;
  epoca: number;
  largura: number;
  altura: number;
  /** 0 em mundos 2D. */
  profundidade: number;
  /** Posições quantizadas: 0..65535 sobre a largura/altura/profundidade. */
  x: Uint16Array;
  y: Uint16Array;
  /** Em 2D, tudo zero. */
  z: Uint16Array;
  tipo: Uint8Array;
  /** Energia quantizada 0..255 (brilho). */
  energia: Uint8Array;
  /** Ligações: pares (a, b) de índices de partículas, achatados. Numa fita de RNA, a vem antes de b (5'→3'). */
  ligacoes: Uint32Array;
  /** Pares de bases (a, b), achatados. */
  pares: Uint32Array;
}

export function decodificarFrame(buf: ArrayBuffer): Frame {
  if (buf.byteLength < TAM_CABECALHO) throw new Error('frame curto demais');
  const dv = new DataView(buf);
  if (dv.getUint8(0) !== MAGIA || dv.getUint8(1) !== VERSAO_FRAME) {
    throw new Error('frame com magia ou versão desconhecida');
  }
  const n = dv.getUint32(16, true);
  if (buf.byteLength < TAM_CABECALHO + n * 6) throw new Error('frame truncado');
  let o = TAM_CABECALHO;
  const x = new Uint16Array(buf, o, n);
  o += 2 * n;
  const y = new Uint16Array(buf, o, n);
  o += 2 * n;
  const tipo = new Uint8Array(buf, o, n);
  o += n;
  const energia = new Uint8Array(buf, o, n);
  o += n;
  const flags = dv.getUint16(2, true);
  let z = new Uint16Array(n);
  let profundidade = 0;
  if (flags & FLAG_3D) {
    if (buf.byteLength < o + 4 + 2 * n) throw new Error('frame truncado');
    profundidade = dv.getFloat32(o, true);
    o += 4;
    // Cópia: o deslocamento pode não ser múltiplo de 2.
    z = new Uint16Array(buf.slice(o, o + 2 * n));
    o += 2 * n;
  }
  const lista = (flag: number) => {
    if (!(flags & flag)) return new Uint32Array(0);
    if (buf.byteLength < o + 4) throw new Error('frame truncado');
    const m = dv.getUint32(o, true);
    o += 4;
    if (buf.byteLength < o + 8 * m) throw new Error('frame truncado');
    // Cópia: o deslocamento pode não ser múltiplo de 4.
    const v = new Uint32Array(buf.slice(o, o + 8 * m));
    o += 8 * m;
    return v;
  };
  const ligacoes = lista(FLAG_LIGACOES);
  const pares = lista(FLAG_PARES);
  return {
    seq: dv.getUint32(4, true),
    // Ticks cabem com folga em 2^53 (seriam milhões de anos a 30 ticks/s).
    tick: Number(dv.getBigUint64(8, true)),
    n,
    epoca: dv.getUint32(20, true),
    largura: dv.getFloat32(24, true),
    altura: dv.getFloat32(28, true),
    profundidade,
    x,
    y,
    z,
    tipo,
    energia,
    ligacoes,
    pares,
  };
}
