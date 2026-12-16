/**
 * Renderizador WebGL2 instanciado.
 *
 * Um quad por partícula (4 vértices em TRIANGLE_STRIP, gerados por gl_VertexID),
 * com cor por tipo, brilho por energia e halo com blending aditivo. Os bytes do
 * frame vão direto para os buffers de instâncias, sem objetos por partícula.
 *
 * Interpolação: guardamos o frame anterior e o atual em dois conjuntos de
 * buffers. O shader mistura as posições conforme o tempo desde a chegada do
 * frame atual, então o movimento fica suave mesmo se a simulação roda abaixo
 * de 60 ticks/s (com cerca de um frame de atraso).
 */

import type { Frame } from '../rede/frame';
import { Camera } from './camera';
import { PALETA, corRgb } from './paleta';

const VS_PARTICULAS = `#version 300 es
layout(location = 0) in float a_xAnt;
layout(location = 1) in float a_yAnt;
layout(location = 2) in float a_x;
layout(location = 3) in float a_y;
layout(location = 4) in uint a_tipo;
layout(location = 5) in float a_energia;
uniform vec2 u_mundo;
uniform vec2 u_desloc;
uniform vec2 u_centro;
uniform float u_ppu;
uniform vec2 u_tela;
uniform float u_alfa;
uniform float u_raio;
uniform float u_raioMinPx;
uniform vec3 u_cores[16];
out vec2 v_uv;
out vec3 v_cor;
const float HALO = 2.5;
void main() {
  vec2 ant = vec2(a_xAnt, a_yAnt);
  vec2 atual = vec2(a_x, a_y);
  vec2 d = atual - ant;
  // Saltos maiores que meio mundo = atravessou a borda toroidal: não interpola.
  vec2 p = (abs(d.x) > 0.5 || abs(d.y) > 0.5) ? atual : mix(ant, atual, u_alfa);
  vec2 noMundo = p * u_mundo + u_desloc;
  vec2 canto = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1)) * 2.0 - 1.0;
  float raioPx = max(u_raio * u_ppu, u_raioMinPx);
  vec2 px = (noMundo - u_centro) * u_ppu + canto * raioPx * HALO;
  gl_Position = vec4(px / (u_tela * 0.5) * vec2(1.0, -1.0), 0.0, 1.0);
  v_uv = canto * HALO;
  v_cor = u_cores[a_tipo % 16u] * (0.6 + 0.8 * a_energia);
}`;

const FS_PARTICULAS = `#version 300 es
precision mediump float;
in vec2 v_uv;
in vec3 v_cor;
uniform float u_intensidadeHalo;
out vec4 saida;
void main() {
  float r = length(v_uv);
  if (r > 2.5) discard;
  float nucleo = 1.0 - smoothstep(0.7, 1.0, r);
  float halo = exp(-r * r * 1.4) * u_intensidadeHalo;
  // Cor pré-multiplicada: o núcleo cobre o que está atrás (alfa 1) e o halo
  // soma luz (alfa 0). Assim aglomerados densos não estouram para o branco.
  saida = vec4(v_cor * (nucleo * 0.9 + halo * (1.0 - nucleo)), nucleo);
}`;

const VS_FUNDO = `#version 300 es
uniform vec4 u_ret;
uniform vec2 u_centro;
uniform float u_ppu;
uniform vec2 u_tela;
void main() {
  vec2 canto = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1));
  vec2 p = u_ret.xy + canto * u_ret.zw;
  vec2 px = (p - u_centro) * u_ppu;
  gl_Position = vec4(px / (u_tela * 0.5) * vec2(1.0, -1.0), 0.0, 1.0);
}`;

const FS_FUNDO = `#version 300 es
precision mediump float;
uniform vec4 u_cor;
out vec4 saida;
void main() { saida = u_cor; }`;

function compilar(gl: WebGL2RenderingContext, vs: string, fs: string): WebGLProgram {
  const prog = gl.createProgram()!;
  for (const [tipo, fonte] of [
    [gl.VERTEX_SHADER, vs],
    [gl.FRAGMENT_SHADER, fs],
  ] as const) {
    const s = gl.createShader(tipo)!;
    gl.shaderSource(s, fonte);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
      throw new Error('shader: ' + gl.getShaderInfoLog(s));
    }
    gl.attachShader(prog, s);
  }
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    throw new Error('programa: ' + gl.getProgramInfoLog(prog));
  }
  return prog;
}

function uniforms(gl: WebGL2RenderingContext, prog: WebGLProgram, nomes: string[]) {
  const u: Record<string, WebGLUniformLocation | null> = {};
  for (const n of nomes) u[n] = gl.getUniformLocation(prog, n);
  return u;
}

export class Renderizador {
  readonly camera = new Camera();
  private gl: WebGL2RenderingContext;
  private progP: WebGLProgram;
  private progF: WebGLProgram;
  private uP: Record<string, WebGLUniformLocation | null>;
  private uF: Record<string, WebGLUniformLocation | null>;
  private vao: WebGLVertexArrayObject;
  private vaoVazio: WebGLVertexArrayObject;
  /** Dois conjuntos [x, y] de buffers: anterior e atual se alternam. */
  private posicoes: [WebGLBuffer, WebGLBuffer][];
  private atual = 0;
  private bufTipo: WebGLBuffer;
  private bufEnergia: WebGLBuffer;
  private n = 0;
  private epoca = -1;
  private chegada = 0;
  private intervalo = 1000 / 30;
  private mundo = { w: 1, h: 1, toro: true };
  private ultimoQuadro = performance.now();
  private cores: Float32Array;

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('Este navegador não suporta WebGL2.');
    this.gl = gl;
    this.progP = compilar(gl, VS_PARTICULAS, FS_PARTICULAS);
    this.progF = compilar(gl, VS_FUNDO, FS_FUNDO);
    this.uP = uniforms(gl, this.progP, [
      'u_mundo', 'u_desloc', 'u_centro', 'u_ppu', 'u_tela', 'u_alfa', 'u_raio', 'u_raioMinPx', 'u_cores', 'u_intensidadeHalo',
    ]);
    this.uF = uniforms(gl, this.progF, ['u_ret', 'u_centro', 'u_ppu', 'u_tela', 'u_cor']);
    this.vao = gl.createVertexArray()!;
    this.vaoVazio = gl.createVertexArray()!;
    this.posicoes = [
      [gl.createBuffer()!, gl.createBuffer()!],
      [gl.createBuffer()!, gl.createBuffer()!],
    ];
    this.bufTipo = gl.createBuffer()!;
    this.bufEnergia = gl.createBuffer()!;
    this.cores = new Float32Array(16 * 3);
    PALETA.forEach((hex, i) => this.cores.set(corRgb(hex), i * 3));
    this.redimensionar();
  }

  definirMundo(largura: number, altura: number, toroidal: boolean) {
    const mudou = largura !== this.mundo.w || altura !== this.mundo.h || toroidal !== this.mundo.toro;
    this.mundo = { w: largura, h: altura, toro: toroidal };
    this.camera.definirMundo(largura, altura, toroidal);
    if (mudou) this.camera.enquadrar(innerWidth, innerHeight, true);
  }

  enquadrar() {
    this.camera.enquadrar(innerWidth, innerHeight);
  }

  redimensionar() {
    const dpr = Math.min(devicePixelRatio || 1, 2);
    this.canvas.width = Math.round(innerWidth * dpr);
    this.canvas.height = Math.round(innerHeight * dpr);
    this.canvas.style.width = innerWidth + 'px';
    this.canvas.style.height = innerHeight + 'px';
  }

  private enviarFloatU16(buf: WebGLBuffer, dados: Uint16Array) {
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, dados, gl.STREAM_DRAW);
  }

  receberFrame(f: Frame) {
    const gl = this.gl;
    const agora = performance.now();
    const salto = f.epoca !== this.epoca || f.n !== this.n;
    if (!salto) {
      // Estimativa suave do intervalo entre frames, para a interpolação.
      const dt = Math.min(Math.max(agora - this.chegada, 5), 250);
      this.intervalo = this.intervalo * 0.8 + dt * 0.2;
    }
    this.chegada = agora;
    const novo = salto ? this.atual : 1 - this.atual;
    this.enviarFloatU16(this.posicoes[novo][0], f.x);
    this.enviarFloatU16(this.posicoes[novo][1], f.y);
    if (salto) {
      // Partículas nasceram/morreram (ou primeiro frame): sem interpolação.
      this.enviarFloatU16(this.posicoes[1 - novo][0], f.x);
      this.enviarFloatU16(this.posicoes[1 - novo][1], f.y);
    }
    this.atual = novo;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufTipo);
    gl.bufferData(gl.ARRAY_BUFFER, f.tipo, gl.STREAM_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufEnergia);
    gl.bufferData(gl.ARRAY_BUFFER, f.energia, gl.STREAM_DRAW);
    this.n = f.n;
    this.epoca = f.epoca;
    this.configurarVao();
  }

  private configurarVao() {
    const gl = this.gl;
    gl.bindVertexArray(this.vao);
    const ant = this.posicoes[1 - this.atual];
    const cur = this.posicoes[this.atual];
    const bufs = [ant[0], ant[1], cur[0], cur[1]];
    bufs.forEach((b, loc) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 1, gl.UNSIGNED_SHORT, true, 0, 0);
      gl.vertexAttribDivisor(loc, 1);
    });
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufTipo);
    gl.enableVertexAttribArray(4);
    gl.vertexAttribIPointer(4, 1, gl.UNSIGNED_BYTE, 0, 0);
    gl.vertexAttribDivisor(4, 1);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufEnergia);
    gl.enableVertexAttribArray(5);
    gl.vertexAttribPointer(5, 1, gl.UNSIGNED_BYTE, true, 0, 0);
    gl.vertexAttribDivisor(5, 1);
    gl.bindVertexArray(null);
  }

  /** Desenha um quadro. */
  desenhar() {
    const gl = this.gl;
    const agora = performance.now();
    this.camera.atualizar(Math.min((agora - this.ultimoQuadro) / 1000, 0.1));
    this.ultimoQuadro = agora;
    const dpr = this.canvas.width / innerWidth;
    const cam = this.camera;
    const ppu = cam.ppu * dpr;
    const tela: [number, number] = [this.canvas.width, this.canvas.height];

    gl.viewport(0, 0, tela[0], tela[1]);
    gl.clearColor(0.016, 0.02, 0.035, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);

    const { w, h, toro } = this.mundo;
    {
      // O mundo fica um pouco mais claro que o exterior. No toro, isso marca a
      // cópia "original"; as vizinhas aparecem em volta, mais escuras.
      gl.useProgram(this.progF);
      gl.bindVertexArray(this.vaoVazio);
      gl.uniform4f(this.uF.u_ret, 0, 0, w, h);
      gl.uniform2f(this.uF.u_centro, cam.cx, cam.cy);
      gl.uniform1f(this.uF.u_ppu, ppu);
      gl.uniform2f(this.uF.u_tela, tela[0], tela[1]);
      gl.uniform4f(this.uF.u_cor, 0.035, 0.045, 0.075, 1);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
    if (this.n === 0) return;

    gl.useProgram(this.progP);
    gl.bindVertexArray(this.vao);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    const alfa = Math.min(Math.max((agora - this.chegada) / this.intervalo, 0), 1);
    gl.uniform2f(this.uP.u_mundo, w, h);
    gl.uniform2f(this.uP.u_centro, cam.cx, cam.cy);
    gl.uniform1f(this.uP.u_ppu, ppu);
    gl.uniform2f(this.uP.u_tela, tela[0], tela[1]);
    gl.uniform1f(this.uP.u_alfa, alfa);
    gl.uniform1f(this.uP.u_raio, 4);
    gl.uniform1f(this.uP.u_raioMinPx, 1.3 * dpr);
    gl.uniform1f(this.uP.u_intensidadeHalo, 0.22);
    gl.uniform3fv(this.uP.u_cores, this.cores);

    // No toro, desenha todas as cópias do mundo que aparecem na tela
    // (numa tela larga podem ser mais de 3 por eixo).
    const meiaW = tela[0] / 2 / ppu;
    const meiaH = tela[1] / 2 / ppu;
    const faixa = (centro: number, meia: number, tamanho: number) =>
      toro ? [Math.floor((centro - meia) / tamanho), Math.floor((centro + meia) / tamanho)] : [0, 0];
    const [x0, x1] = faixa(cam.cx, meiaW, w);
    const [y0, y1] = faixa(cam.cy, meiaH, h);
    for (let ox = x0; ox <= x1; ox++) {
      for (let oy = y0; oy <= y1; oy++) {
        gl.uniform2f(this.uP.u_desloc, ox * w, oy * h);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.n);
      }
    }
    gl.disable(gl.BLEND);
    gl.bindVertexArray(null);
  }
}
