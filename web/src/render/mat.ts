/** Álgebra mínima para a câmera 3D (matrizes 4x4 em coluna, como o WebGL). */

export type V3 = [number, number, number];

export const soma = (a: V3, b: V3): V3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const escala = (a: V3, k: number): V3 => [a[0] * k, a[1] * k, a[2] * k];
export const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: V3, b: V3): V3 => [
  a[1] * b[2] - a[2] * b[1],
  a[2] * b[0] - a[0] * b[2],
  a[0] * b[1] - a[1] * b[0],
];
export const norma = (a: V3) => Math.hypot(a[0], a[1], a[2]);
export const unit = (a: V3): V3 => escala(a, 1 / (norma(a) || 1));

/** Projeção perspectiva (fov vertical em radianos). */
export function perspectiva(fov: number, aspecto: number, perto: number, longe: number): Float32Array {
  const f = 1 / Math.tan(fov / 2);
  const nf = 1 / (perto - longe);
  return new Float32Array([
    f / aspecto, 0, 0, 0,
    0, f, 0, 0,
    0, 0, (longe + perto) * nf, -1,
    0, 0, 2 * longe * perto * nf, 0,
  ]);
}

/** Matriz de visão a partir da base da câmera (direita, cima, frente) e do olho. */
export function visao(olho: V3, dir: V3, cima: V3, frente: V3): Float32Array {
  return new Float32Array([
    dir[0], cima[0], -frente[0], 0,
    dir[1], cima[1], -frente[1], 0,
    dir[2], cima[2], -frente[2], 0,
    -dot(dir, olho), -dot(cima, olho), dot(frente, olho), 1,
  ]);
}

export function multiplicar(a: Float32Array, b: Float32Array): Float32Array {
  const o = new Float32Array(16);
  for (let c = 0; c < 4; c++)
    for (let r = 0; r < 4; r++) {
      let s = 0;
      for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k];
      o[c * 4 + r] = s;
    }
  return o;
}
