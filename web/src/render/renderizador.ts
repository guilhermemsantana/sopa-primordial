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
import type { InfoQuimica } from '../tipos/InfoQuimica';
import type { Borda } from '../tipos/Borda';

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
uniform sampler2D u_cores;
out vec2 v_uv;
out vec3 v_cor;
const float HALO = 2.5;
void main() {
  vec2 ant = vec2(a_xAnt, a_yAnt);
  vec2 atual = vec2(a_x, a_y);
  vec2 d = atual - ant;
  // Saltos grandes = atravessou a borda toroidal ou a vaga foi reaproveitada: não interpola.
  vec2 p = (abs(d.x) > 0.05 || abs(d.y) > 0.05) ? atual : mix(ant, atual, u_alfa);
  vec2 noMundo = p * u_mundo + u_desloc;
  vec2 canto = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1)) * 2.0 - 1.0;
  // Cor (rgb) e raio relativo (a) por tipo; a = 0 é partícula morta: não desenha.
  vec4 c = texelFetch(u_cores, ivec2(int(a_tipo), 0), 0);
  if (c.a == 0.0) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); v_uv = vec2(0.0); v_cor = vec3(0.0); return; }
  float raioPx = max(u_raio * c.a * 4.0 * u_ppu, u_raioMinPx);
  vec2 px = (noMundo - u_centro) * u_ppu + canto * raioPx * HALO;
  gl_Position = vec4(px / (u_tela * 0.5) * vec2(1.0, -1.0), 0.0, 1.0);
  v_uv = canto * HALO;
  v_cor = c.rgb * (0.6 + 0.8 * a_energia);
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

/**
 * Ligações covalentes: linhas entre as partículas ligadas. Usa os mesmos
 * buffers de posição, agora por vértice, com um buffer de índices (pares).
 */
const VS_LIGACOES = `#version 300 es
layout(location = 0) in float a_xAnt;
layout(location = 1) in float a_yAnt;
layout(location = 2) in float a_x;
layout(location = 3) in float a_y;
layout(location = 4) in uint a_tipo;
uniform vec2 u_mundo;
uniform vec2 u_desloc;
uniform vec2 u_centro;
uniform float u_ppu;
uniform vec2 u_tela;
uniform float u_alfa;
uniform sampler2D u_cores;
out vec3 v_cor;
void main() {
  vec2 ant = vec2(a_xAnt, a_yAnt);
  vec2 atual = vec2(a_x, a_y);
  vec2 d = atual - ant;
  vec2 p = (abs(d.x) > 0.05 || abs(d.y) > 0.05) ? atual : mix(ant, atual, u_alfa);
  vec2 px = (p * u_mundo + u_desloc - u_centro) * u_ppu;
  gl_Position = vec4(px / (u_tela * 0.5) * vec2(1.0, -1.0), 0.0, 1.0);
  v_cor = texelFetch(u_cores, ivec2(int(a_tipo), 0), 0).rgb;
}`;

const FS_LIGACOES = `#version 300 es
precision mediump float;
in vec3 v_cor;
out vec4 saida;
void main() {
  // Clara e meio transparente: aparece sobre as bolinhas sem escondê-las.
  saida = vec4(mix(v_cor, vec3(1.0), 0.45) * 0.8, 0.8);
}`;

const VS_FUNDO = `#version 300 es
uniform vec4 u_ret;
uniform vec2 u_centro;
uniform float u_ppu;
uniform vec2 u_tela;
out vec2 v_uv;
void main() {
  vec2 canto = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1));
  v_uv = canto;
  vec2 p = u_ret.xy + canto * u_ret.zw;
  vec2 px = (p - u_centro) * u_ppu;
  gl_Position = vec4(px / (u_tela * 0.5) * vec2(1.0, -1.0), 0.0, 1.0);
}`;

const FS_FUNDO = `#version 300 es
precision mediump float;
uniform vec4 u_cor;
uniform sampler2D u_zonas;
uniform float u_usarZonas;
in vec2 v_uv;
out vec4 saida;
void main() {
  saida = u_usarZonas > 0.5 ? texture(u_zonas, v_uv) : u_cor;
}`;

/** Clarão de um raio: brilho radial que some em meio segundo. */
const FS_CLARAO = `#version 300 es
precision mediump float;
uniform float u_forca;
in vec2 v_uv;
out vec4 saida;
void main() {
  float r = length(v_uv * 2.0 - 1.0);
  float b = exp(-r * r * 6.0) * u_forca;
  saida = vec4(vec3(0.75, 0.8, 1.0) * b, 0.0);
}`;

/** Cores de fundo de cada zona (atmosfera, poça, argila, oceano, fonte, uniforme). */
const COR_ZONA: [number, number, number][] = [
  [0.07, 0.07, 0.11],
  [0.05, 0.13, 0.15],
  [0.13, 0.09, 0.06],
  [0.02, 0.05, 0.10],
  [0.16, 0.05, 0.03],
  [0.03, 0.05, 0.08],
];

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
  private progC: WebGLProgram;
  private uC: Record<string, WebGLUniformLocation | null>;
  private progL: WebGLProgram;
  private uL: Record<string, WebGLUniformLocation | null>;
  private vaoLig: WebGLVertexArrayObject;
  private bufLig: WebGLBuffer;
  private nLig = 0;
  private texCores: WebGLTexture;
  private texZonas: WebGLTexture;
  private temZonas = false;
  private clarao: { x: number; y: number; t: number } | null = null;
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
  private mundo = { w: 1, h: 1, toroX: true, toroY: true };
  private ultimoQuadro = performance.now();

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', { antialias: false, alpha: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('Este navegador não suporta WebGL2.');
    this.gl = gl;
    this.progP = compilar(gl, VS_PARTICULAS, FS_PARTICULAS);
    this.progF = compilar(gl, VS_FUNDO, FS_FUNDO);
    this.uP = uniforms(gl, this.progP, [
      'u_mundo', 'u_desloc', 'u_centro', 'u_ppu', 'u_tela', 'u_alfa', 'u_raio', 'u_raioMinPx', 'u_cores', 'u_intensidadeHalo',
    ]);
    this.uF = uniforms(gl, this.progF, ['u_ret', 'u_centro', 'u_ppu', 'u_tela', 'u_cor', 'u_zonas', 'u_usarZonas']);
    this.progC = compilar(gl, VS_FUNDO, FS_CLARAO);
    this.uC = uniforms(gl, this.progC, ['u_ret', 'u_centro', 'u_ppu', 'u_tela', 'u_forca']);
    this.progL = compilar(gl, VS_LIGACOES, FS_LIGACOES);
    this.uL = uniforms(gl, this.progL, ['u_mundo', 'u_desloc', 'u_centro', 'u_ppu', 'u_tela', 'u_alfa', 'u_cores']);
    this.vaoLig = gl.createVertexArray()!;
    this.bufLig = gl.createBuffer()!;
    this.texCores = gl.createTexture()!;
    this.texZonas = gl.createTexture()!;
    this.vao = gl.createVertexArray()!;
    this.vaoVazio = gl.createVertexArray()!;
    this.posicoes = [
      [gl.createBuffer()!, gl.createBuffer()!],
      [gl.createBuffer()!, gl.createBuffer()!],
    ];
    this.bufTipo = gl.createBuffer()!;
    this.bufEnergia = gl.createBuffer()!;
    this.definirQuimica(null);
    this.redimensionar();
  }

  definirMundo(largura: number, altura: number, borda: Borda) {
    const toroX = borda !== 'paredes';
    const toroY = borda === 'toroidal';
    const m = this.mundo;
    const mudou = largura !== m.w || altura !== m.h || toroX !== m.toroX || toroY !== m.toroY;
    this.mundo = { w: largura, h: altura, toroX, toroY };
    this.camera.definirMundo(largura, altura, toroX, toroY);
    if (mudou) this.camera.enquadrar(innerWidth, innerHeight, true);
  }

  /** Cores e tamanhos por espécie e o mapa de zonas (ou a paleta do modo livre). */
  definirQuimica(q: InfoQuimica | null) {
    const gl = this.gl;
    const dados = new Uint8Array(256 * 4);
    if (q) {
      q.especies.forEach((e, i) => {
        const raio = 0.5 + 0.45 * Math.log2(1 + e.massa / 30); // maior massa, maior bolinha
        dados.set([e.cor[0], e.cor[1], e.cor[2], Math.min(255, Math.round((raio / 4) * 255))], i * 4);
      });
    } else {
      for (let i = 0; i < 255; i++) {
        const [r, g, b] = corRgb(PALETA[i % PALETA.length]);
        dados.set([r * 255, g * 255, b * 255, 64], i * 4); // raio relativo 1
      }
    }
    // Tipo 255 = partícula morta: alfa 0.
    gl.bindTexture(gl.TEXTURE_2D, this.texCores);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 256, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, dados);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);

    this.temZonas = !!q;
    if (q) {
      const { colunas, linhas, zona, temperatura } = q.zonas;
      const z = new Uint8Array(colunas * linhas * 4);
      for (let c = 0; c < colunas * linhas; c++) {
        const base = COR_ZONA[zona[c]] ?? COR_ZONA[5];
        // Água mais quente puxa para o vermelho (perto das fontes).
        const calor = Math.min(Math.max((temperatura[c] - 300) / 70, 0), 1) * 0.12;
        z.set([(base[0] + calor) * 255, base[1] * 255, Math.max(base[2] - calor * 0.5, 0) * 255, 255], c * 4);
      }
      gl.bindTexture(gl.TEXTURE_2D, this.texZonas);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, colunas, linhas, 0, gl.RGBA, gl.UNSIGNED_BYTE, z);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    }
    gl.bindTexture(gl.TEXTURE_2D, null);
  }

  /** Mostra o clarão de um raio em (x, y), no mundo. */
  raio(x: number, y: number) {
    this.clarao = { x, y, t: performance.now() };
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
    this.nLig = f.ligacoes.length;
    if (this.nLig > 0) {
      gl.bindVertexArray(null);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.bufLig);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, f.ligacoes, gl.STREAM_DRAW);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, null);
    }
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

    // Mesmos buffers, por vértice, para as linhas das ligações.
    gl.bindVertexArray(this.vaoLig);
    bufs.forEach((b, loc) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 1, gl.UNSIGNED_SHORT, true, 0, 0);
      gl.vertexAttribDivisor(loc, 0);
    });
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufTipo);
    gl.enableVertexAttribArray(4);
    gl.vertexAttribIPointer(4, 1, gl.UNSIGNED_BYTE, 0, 0);
    gl.vertexAttribDivisor(4, 0);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.bufLig);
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

    const { w, h, toroX, toroY } = this.mundo;
    // Cópias do mundo visíveis na tela (no toro, numa tela larga, podem ser
    // mais de 3 por eixo; com paredes, só a original).
    const meiaW = tela[0] / 2 / ppu;
    const meiaH = tela[1] / 2 / ppu;
    const faixa = (envolve: boolean, centro: number, meia: number, tamanho: number) =>
      envolve ? [Math.floor((centro - meia) / tamanho), Math.floor((centro + meia) / tamanho)] : [0, 0];
    const [x0, x1] = faixa(toroX, cam.cx, meiaW, w);
    const [y0, y1] = faixa(toroY, cam.cy, meiaH, h);
    {
      // Fundo do mundo: mapa de zonas (química) ou um retângulo mais claro.
      gl.useProgram(this.progF);
      gl.bindVertexArray(this.vaoVazio);
      gl.uniform2f(this.uF.u_centro, cam.cx, cam.cy);
      gl.uniform1f(this.uF.u_ppu, ppu);
      gl.uniform2f(this.uF.u_tela, tela[0], tela[1]);
      gl.uniform4f(this.uF.u_cor, 0.035, 0.045, 0.075, 1);
      gl.uniform1f(this.uF.u_usarZonas, this.temZonas ? 1 : 0);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texZonas);
      gl.uniform1i(this.uF.u_zonas, 0);
      const copias = this.temZonas ? [x0, x1, y0, y1] : [0, 0, 0, 0];
      for (let ox = copias[0]; ox <= copias[1]; ox++) {
        for (let oy = copias[2]; oy <= copias[3]; oy++) {
          gl.uniform4f(this.uF.u_ret, ox * w, oy * h, w, h);
          gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        }
      }
    }
    if (this.n === 0) return;

    const alfa = Math.min(Math.max((agora - this.chegada) / this.intervalo, 0), 1);
    gl.useProgram(this.progP);
    gl.bindVertexArray(this.vao);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.uniform2f(this.uP.u_mundo, w, h);
    gl.uniform2f(this.uP.u_centro, cam.cx, cam.cy);
    gl.uniform1f(this.uP.u_ppu, ppu);
    gl.uniform2f(this.uP.u_tela, tela[0], tela[1]);
    gl.uniform1f(this.uP.u_alfa, alfa);
    // As bolinhas são exageradas para aparecerem com o mundo inteiro na tela;
    // no zoom, encolhem em direção ao tamanho físico (ligações ficam visíveis).
    const encolher = Math.min(Math.max(Math.sqrt(cam.ppuBase / cam.ppu), 0.35), 1);
    gl.uniform1f(this.uP.u_raio, 4 * encolher);
    gl.uniform1f(this.uP.u_raioMinPx, 1.3 * dpr);
    gl.uniform1f(this.uP.u_intensidadeHalo, 0.22);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.texCores);
    gl.uniform1i(this.uP.u_cores, 0);

    for (let ox = x0; ox <= x1; ox++) {
      for (let oy = y0; oy <= y1; oy++) {
        gl.uniform2f(this.uP.u_desloc, ox * w, oy * h);
        gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.n);
      }
    }
    if (this.nLig > 0) {
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      // Ligações por cima das bolinhas: mostram as cadeias e os lipídios.
      gl.useProgram(this.progL);
      gl.bindVertexArray(this.vaoLig);
      gl.uniform2f(this.uL.u_mundo, w, h);
      gl.uniform2f(this.uL.u_centro, cam.cx, cam.cy);
      gl.uniform1f(this.uL.u_ppu, ppu);
      gl.uniform2f(this.uL.u_tela, tela[0], tela[1]);
      gl.uniform1f(this.uL.u_alfa, alfa);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texCores);
      gl.uniform1i(this.uL.u_cores, 0);
      for (let ox = x0; ox <= x1; ox++) {
        for (let oy = y0; oy <= y1; oy++) {
          gl.uniform2f(this.uL.u_desloc, ox * w, oy * h);
          gl.drawElements(gl.LINES, this.nLig, gl.UNSIGNED_INT, 0);
        }
      }
    }
    const c = this.clarao;
    if (c) {
      const forca = 1 - (agora - c.t) / 500;
      if (forca <= 0) this.clarao = null;
      else {
        gl.useProgram(this.progC);
        gl.bindVertexArray(this.vaoVazio);
        gl.blendFunc(gl.ONE, gl.ONE);
        const r = 90;
        gl.uniform2f(this.uC.u_centro, cam.cx, cam.cy);
        gl.uniform1f(this.uC.u_ppu, ppu);
        gl.uniform2f(this.uC.u_tela, tela[0], tela[1]);
        gl.uniform1f(this.uC.u_forca, forca * 0.8);
        for (let ox = x0; ox <= x1; ox++) {
          gl.uniform4f(this.uC.u_ret, c.x - r + ox * w, c.y - r, 2 * r, 2 * r);
          gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
        }
      }
    }
    gl.disable(gl.BLEND);
    gl.bindVertexArray(null);
  }
}
