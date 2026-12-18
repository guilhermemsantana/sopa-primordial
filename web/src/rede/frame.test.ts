import { describe, expect, it } from 'vitest';
import { decodificarFrame, TAM_CABECALHO } from './frame';

/** Monta um frame igual ao que o servidor codifica. */
function montar(n: number): ArrayBuffer {
  const buf = new ArrayBuffer(TAM_CABECALHO + n * 6);
  const dv = new DataView(buf);
  dv.setUint8(0, 0x53);
  dv.setUint8(1, 1);
  dv.setUint32(4, 7, true);
  dv.setBigUint64(8, 123456n, true);
  dv.setUint32(16, n, true);
  dv.setUint32(20, 3, true);
  dv.setFloat32(24, 1000, true);
  dv.setFloat32(28, 500, true);
  for (let i = 0; i < n; i++) {
    dv.setUint16(TAM_CABECALHO + 2 * i, i * 100, true);
    dv.setUint16(TAM_CABECALHO + 2 * n + 2 * i, 65535 - i, true);
    dv.setUint8(TAM_CABECALHO + 4 * n + i, i % 6);
    dv.setUint8(TAM_CABECALHO + 5 * n + i, 200);
  }
  return buf;
}

describe('decodificarFrame', () => {
  it('lê cabeçalho e colunas', () => {
    const f = decodificarFrame(montar(5));
    expect(f).toMatchObject({ seq: 7, tick: 123456, n: 5, epoca: 3, largura: 1000, altura: 500 });
    expect(Array.from(f.x)).toEqual([0, 100, 200, 300, 400]);
    expect(Array.from(f.y)).toEqual([65535, 65534, 65533, 65532, 65531]);
    expect(Array.from(f.tipo)).toEqual([0, 1, 2, 3, 4]);
    expect(f.energia[4]).toBe(200);
  });

  it('lê as ligações depois do corpo, mesmo desalinhadas', () => {
    const n = 3; // 32 + 18 bytes: as ligações começam fora do múltiplo de 4
    const corpo = montar(n);
    const buf = new ArrayBuffer(corpo.byteLength + 4 + 16);
    new Uint8Array(buf).set(new Uint8Array(corpo));
    const dv = new DataView(buf);
    dv.setUint16(2, 1, true);
    const o = corpo.byteLength;
    dv.setUint32(o, 2, true);
    [0, 1, 1, 2].forEach((v, k) => dv.setUint32(o + 4 + 4 * k, v, true));
    const f = decodificarFrame(buf);
    expect(Array.from(f.ligacoes)).toEqual([0, 1, 1, 2]);
    expect(() => decodificarFrame(buf.slice(0, buf.byteLength - 4))).toThrow();
  });

  it('lê a profundidade e o z (mundo 3D) antes das ligações', () => {
    const n = 3;
    const corpo = montar(n);
    const buf = new ArrayBuffer(corpo.byteLength + 4 + 2 * n + 4 + 8);
    new Uint8Array(buf).set(new Uint8Array(corpo));
    const dv = new DataView(buf);
    dv.setUint16(2, 1 | 2, true);
    let o = corpo.byteLength;
    dv.setFloat32(o, 480, true);
    o += 4;
    [0, 32768, 65535].forEach((v, k) => dv.setUint16(o + 2 * k, v, true));
    o += 2 * n;
    dv.setUint32(o, 1, true);
    dv.setUint32(o + 4, 0, true);
    dv.setUint32(o + 8, 2, true);
    const f = decodificarFrame(buf);
    expect(f.profundidade).toBe(480);
    expect(Array.from(f.z)).toEqual([0, 32768, 65535]);
    expect(Array.from(f.ligacoes)).toEqual([0, 2]);
  });

  it('lê os pares de bases depois das ligações', () => {
    const n = 4;
    const corpo = montar(n);
    const buf = new ArrayBuffer(corpo.byteLength + 12 + 12);
    new Uint8Array(buf).set(new Uint8Array(corpo));
    const dv = new DataView(buf);
    dv.setUint16(2, 1 | 4, true);
    let o = corpo.byteLength;
    [1, 0, 1].forEach((v, k) => dv.setUint32(o + 4 * k, v, true));
    o += 12;
    [1, 2, 3].forEach((v, k) => dv.setUint32(o + 4 * k, v, true));
    const f = decodificarFrame(buf);
    expect(Array.from(f.ligacoes)).toEqual([0, 1]);
    expect(Array.from(f.pares)).toEqual([2, 3]);
  });

  it('rejeita frame truncado ou com magia errada', () => {
    expect(() => decodificarFrame(montar(5).slice(0, 40))).toThrow();
    const ruim = montar(1);
    new DataView(ruim).setUint8(0, 0);
    expect(() => decodificarFrame(ruim)).toThrow();
  });
});
