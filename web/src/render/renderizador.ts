/**
 * Renderizador WebGL2 em 3D.
 *
 * - Moléculas: esferas "impostoras" instanciadas (um quadrado virado para a
 *   câmera por partícula; o fragment shader desenha a esfera iluminada e grava
 *   a profundidade certa, então elas se cruzam e se escondem corretamente).
 * - Ligações: cilindros (quadrados alongados com sombreado de cilindro) entre
 *   os centros das moléculas ligadas.
 * - Cenário: fundo do mar, superfície da água, poças, argila e as chaminés das
 *   fontes hidrotermais, em volumes translúcidos; névoa azul embaixo d'água e
 *   escura no ar, que dá noção de profundidade.
 *
 * Os bytes do frame vão direto para os buffers de instâncias. Guardamos o
 * frame anterior e o atual: o shader interpola as posições conforme o tempo
 * desde a chegada do atual, então o movimento fica suave mesmo abaixo de 60
 * ticks/s.
 *
 * Espaço de desenho: (x, altura - y, z). O y do mundo cresce para baixo.
 */

import type { Frame } from '../rede/frame';
import { Camera, FOV } from './camera';
import { PALETA, corRgb } from './paleta';
import type { V3 } from './mat';
import type { InfoQuimica } from '../tipos/InfoQuimica';

/** Raio das partículas do modo livre (unidades do mundo). */
const RAIO_LIVRE = 3;

/** Névoa: cor e densidade no ar e embaixo d'água. */
const NEVOA_AR: V3 = [0.03, 0.035, 0.07];
const NEVOA_AGUA: V3 = [0.01, 0.05, 0.1];

const GLSL_NEVOA = `
uniform vec3 u_olho;
uniform float u_nivelAgua;
uniform float u_densNevoa;
vec3 nevoa(vec3 cor, vec3 p) {
  float d = distance(p, u_olho);
  // Embaixo d'água a névoa é mais azul e mais densa.
  bool agua = p.y < u_nivelAgua;
  vec3 c = agua ? vec3(${NEVOA_AGUA.join(',')}) : vec3(${NEVOA_AR.join(',')});
  float k = 1.0 - exp(-d * u_densNevoa * (agua ? 1.6 : 0.8));
  return mix(cor, c, clamp(k, 0.0, 0.92));
}`;

const VS_ESFERAS = `#version 300 es
layout(location = 0) in float a_xAnt;
layout(location = 1) in float a_yAnt;
layout(location = 2) in float a_zAnt;
layout(location = 3) in float a_x;
layout(location = 4) in float a_y;
layout(location = 5) in float a_z;
layout(location = 6) in uint a_tipo;
layout(location = 7) in float a_energia;
uniform vec3 u_mundo;
uniform mat4 u_pv;
uniform vec3 u_dir;
uniform vec3 u_cima;
uniform vec3 u_olho;
uniform float u_alfa;
uniform float u_escala;
uniform float u_minPx;
uniform float u_pxParaMundo;
uniform int u_selecionada;
uniform sampler2D u_cores;
out vec2 v_uv;
flat out vec3 v_cor;
flat out vec3 v_centro;
flat out float v_raio;
flat out float v_sel;
vec3 desenho(vec3 q) {
  return vec3(q.x * u_mundo.x, (1.0 - q.y) * u_mundo.y, q.z * u_mundo.z);
}
void main() {
  vec3 ant = vec3(a_xAnt, a_yAnt, a_zAnt);
  vec3 atual = vec3(a_x, a_y, a_z);
  vec3 d = abs(atual - ant);
  // Saltos grandes = atravessou uma borda que dá a volta ou a vaga foi reaproveitada.
  vec3 q = (d.x > 0.05 || d.y > 0.05 || d.z > 0.05) ? atual : mix(ant, atual, u_alfa);
  vec3 c = desenho(q);
  vec4 t = texelFetch(u_cores, ivec2(int(a_tipo), 0), 0);
  // a = 0: partícula morta.
  if (t.a == 0.0) { gl_Position = vec4(2.0, 2.0, 2.0, 1.0); return; }
  float dist = max(distance(c, u_olho), 1e-3);
  // Raio físico, mas nunca menor que alguns pixels (de longe continuam visíveis).
  float r = max(t.a * 8.0 * u_escala, u_minPx * dist * u_pxParaMundo);
  vec2 canto = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1)) * 2.0 - 1.0;
  // Um pouco maior que o raio: a borda da esfera em perspectiva não é cortada.
  vec3 p = c + (u_dir * canto.x + u_cima * canto.y) * r * 1.15;
  gl_Position = u_pv * vec4(p, 1.0);
  v_uv = canto * 1.15;
  v_cor = t.rgb * (0.55 + 0.6 * a_energia);
  v_centro = c;
  v_raio = r;
  v_sel = gl_InstanceID == u_selecionada ? 1.0 : 0.0;
}`;

const FS_ESFERAS = `#version 300 es
precision highp float;
in vec2 v_uv;
flat in vec3 v_cor;
flat in vec3 v_centro;
flat in float v_raio;
flat in float v_sel;
uniform mat4 u_pv;
uniform vec3 u_dir;
uniform vec3 u_cima;
uniform float u_tempo;
${GLSL_NEVOA}
out vec4 saida;
void main() {
  float r2 = dot(v_uv, v_uv);
  if (r2 > 1.0) {
    // Anel em volta da molécula selecionada.
    if (v_sel > 0.5 && r2 < 1.3) {
      saida = vec4(vec3(1.0, 0.95, 0.6) * (0.7 + 0.3 * sin(u_tempo * 6.0)), 1.0);
      vec4 cl = u_pv * vec4(v_centro, 1.0);
      gl_FragDepth = (cl.z / cl.w) * 0.5 + 0.5 - 1e-5;
      return;
    }
    discard;
  }
  // Direção para a câmera.
  vec3 frente = normalize(cross(u_dir, u_cima));
  float h = sqrt(1.0 - r2);
  // Normal em coordenadas do mundo (frente aponta para a câmera).
  vec3 n = u_dir * v_uv.x + u_cima * v_uv.y + frente * h;
  vec3 p = v_centro + n * v_raio;
  vec3 luz = normalize(u_dir * -0.4 + u_cima * 0.7 + frente * 0.6);
  float dif = max(dot(n, luz), 0.0);
  float esp = pow(max(dot(reflect(-luz, n), frente), 0.0), 24.0);
  float borda = pow(1.0 - h, 3.0);
  vec3 cor = v_cor * (0.42 + 0.9 * dif) + vec3(0.4) * esp + v_cor * borda * 0.4;
  if (v_sel > 0.5) cor = mix(cor, vec3(1.0, 0.95, 0.6), 0.25);
  saida = vec4(nevoa(cor, p), 1.0);
  vec4 cl = u_pv * vec4(p, 1.0);
  gl_FragDepth = (cl.z / cl.w) * 0.5 + 0.5;
}`;

/** Ligações: um quadrado por ligação, alongado entre os dois centros. */
const VS_LIGACOES = `#version 300 es
layout(location = 0) in vec3 a_p0;
layout(location = 1) in vec3 a_p1;
layout(location = 2) in vec3 a_cor;
uniform mat4 u_pv;
uniform vec3 u_olho;
uniform float u_largura;
uniform float u_minPx;
uniform float u_pxParaMundo;
out float v_v;
out vec3 v_cor;
out vec3 v_p;
void main() {
  float t = float(gl_VertexID & 1);
  float lado = float((gl_VertexID >> 1) & 1) * 2.0 - 1.0;
  vec3 p = mix(a_p0, a_p1, t);
  vec3 eixo = a_p1 - a_p0;
  vec3 paraOlho = u_olho - p;
  vec3 perp = cross(eixo, paraOlho);
  float lp = length(perp);
  perp = lp > 1e-6 ? perp / lp : vec3(0.0, 1.0, 0.0);
  float w = max(u_largura, u_minPx * length(paraOlho) * u_pxParaMundo);
  p += perp * lado * w;
  gl_Position = u_pv * vec4(p, 1.0);
  v_v = lado;
  v_cor = a_cor;
  v_p = p;
}`;

const FS_LIGACOES = `#version 300 es
precision highp float;
in float v_v;
in vec3 v_cor;
in vec3 v_p;
${GLSL_NEVOA}
out vec4 saida;
void main() {
  // Sombreado de cilindro: claro no meio, escuro nas bordas.
  float h = sqrt(max(1.0 - v_v * v_v, 0.0));
  vec3 cor = mix(v_cor, vec3(1.0), 0.25) * (0.35 + 0.75 * h);
  saida = vec4(nevoa(cor, v_p), 1.0);
}`;

/** Malhas do cenário: posição e normal por vértice; cor por desenho. */
const VS_MALHA = `#version 300 es
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
uniform mat4 u_pv;
out vec3 v_p;
out vec3 v_n;
void main() {
  v_p = a_pos;
  v_n = a_normal;
  gl_Position = u_pv * vec4(a_pos, 1.0);
}`;

const FS_MALHA = `#version 300 es
precision highp float;
in vec3 v_p;
in vec3 v_n;
uniform vec4 u_cor;
uniform float u_brilho;
uniform float u_grade;
uniform float u_ondas;
uniform float u_tempo;
${GLSL_NEVOA}
out vec4 saida;
void main() {
  vec3 luz = normalize(vec3(-0.4, 1.0, 0.5));
  float dif = 0.55 + 0.45 * abs(dot(normalize(v_n), luz));
  vec3 cor = u_cor.rgb * dif + u_cor.rgb * u_brilho;
  float a = u_cor.a;
  if (u_grade > 0.0) {
    // Grade fina no chão, para dar escala.
    vec2 g = abs(fract(v_p.xz / u_grade - 0.5) - 0.5) / fwidth(v_p.xz / u_grade);
    float linha = 1.0 - min(min(g.x, g.y), 1.0);
    cor += vec3(0.05, 0.07, 0.09) * linha;
  }
  if (u_ondas > 0.0) {
    // Reflexos que andam na superfície da água.
    float o = sin(v_p.x * 0.09 + u_tempo * 0.9) * sin(v_p.z * 0.07 - u_tempo * 0.7)
            + 0.5 * sin((v_p.x + v_p.z) * 0.21 + u_tempo * 1.7);
    cor += vec3(0.25, 0.4, 0.5) * max(o, 0.0) * u_ondas;
    a += max(o, 0.0) * 0.05;
  }
  saida = vec4(nevoa(cor, v_p) * a, a);
}`;

/** Linhas do cenário (arestas do aquário) e o raio. */
const VS_LINHAS = `#version 300 es
layout(location = 0) in vec3 a_pos;
uniform mat4 u_pv;
out vec3 v_p;
void main() {
  v_p = a_pos;
  gl_Position = u_pv * vec4(a_pos, 1.0);
}`;

const FS_LINHAS = `#version 300 es
precision highp float;
in vec3 v_p;
uniform vec4 u_cor;
out vec4 saida;
void main() {
  saida = vec4(u_cor.rgb * u_cor.a, u_cor.a);
}`;

/** Clarão: brilho esférico virado para a câmera. */
const VS_CLARAO = `#version 300 es
uniform mat4 u_pv;
uniform vec3 u_centro;
uniform vec3 u_dir;
uniform vec3 u_cima;
uniform float u_raio;
out vec2 v_uv;
void main() {
  vec2 canto = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1)) * 2.0 - 1.0;
  v_uv = canto;
  gl_Position = u_pv * vec4(u_centro + (u_dir * canto.x + u_cima * canto.y) * u_raio, 1.0);
}`;

const FS_CLARAO = `#version 300 es
precision mediump float;
in vec2 v_uv;
uniform vec3 u_cor;
uniform float u_forca;
out vec4 saida;
void main() {
  float r = length(v_uv);
  float b = exp(-r * r * 5.0) * u_forca;
  saida = vec4(u_cor * b, 0.0);
}`;

/** Céu: gradiente de fundo, em tela cheia. */
const VS_CEU = `#version 300 es
out vec2 v_uv;
void main() {
  vec2 c = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1));
  v_uv = c;
  gl_Position = vec4(c * 2.0 - 1.0, 1.0, 1.0);
}`;

const FS_CEU = `#version 300 es
precision mediump float;
in vec2 v_uv;
uniform vec3 u_baixo;
uniform vec3 u_alto;
out vec4 saida;
void main() {
  saida = vec4(mix(u_baixo, u_alto, smoothstep(0.0, 1.0, v_uv.y)), 1.0);
}`;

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

type Uniforms = Record<string, WebGLUniformLocation | null>;

function uniforms(gl: WebGL2RenderingContext, prog: WebGLProgram): Uniforms {
  const u: Uniforms = {};
  const n = gl.getProgramParameter(prog, gl.ACTIVE_UNIFORMS) as number;
  for (let i = 0; i < n; i++) {
    const nome = gl.getActiveUniform(prog, i)!.name;
    u[nome] = gl.getUniformLocation(prog, nome);
  }
  return u;
}

/** Malha simples (triângulos com normal) montada na CPU. */
class Malha {
  pos: number[] = [];
  nor: number[] = [];
  tri(a: V3, b: V3, c: V3) {
    const u: V3 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    const v: V3 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    const n: V3 = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const l = Math.hypot(...n) || 1;
    for (const p of [a, b, c]) {
      this.pos.push(...p);
      this.nor.push(n[0] / l, n[1] / l, n[2] / l);
    }
  }
  quad(a: V3, b: V3, c: V3, d: V3) {
    this.tri(a, b, c);
    this.tri(a, c, d);
  }
  /** Caixa de `min` a `max` (as seis faces). */
  caixa(min: V3, max: V3) {
    const [x0, y0, z0] = min;
    const [x1, y1, z1] = max;
    this.quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]);
    this.quad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]);
    this.quad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]);
    this.quad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]);
    this.quad([x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]);
    this.quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]);
  }
  /** Cilindro vertical (com tampas) de raio `r`, base em `y0` e topo em `y1`. */
  cilindro(cx: number, cz: number, r0: number, r1: number, y0: number, y1: number, lados = 28) {
    for (let k = 0; k < lados; k++) {
      const a0 = (k / lados) * Math.PI * 2;
      const a1 = ((k + 1) / lados) * Math.PI * 2;
      const p = (a: number, r: number, y: number): V3 => [cx + Math.cos(a) * r, y, cz + Math.sin(a) * r];
      this.quad(p(a0, r0, y0), p(a1, r0, y0), p(a1, r1, y1), p(a0, r1, y1));
      this.tri([cx, y1, cz], p(a1, r1, y1), p(a0, r1, y1));
    }
  }
}

interface Desenho {
  vao: WebGLVertexArrayObject;
  n: number;
  cor: [number, number, number, number];
  brilho?: number;
  grade?: number;
  ondas?: number;
  /** Translúcido: desenhado depois das moléculas, sem gravar profundidade. */
  translucido: boolean;
}

/** Molécula selecionada, para o painel. */
export interface Selecao {
  indice: number;
  tipo: number;
  /** Posição no mundo (y cresce para baixo). */
  x: number;
  y: number;
  z: number;
  /** Contas na mesma molécula (1 = solta). */
  tamanho: number;
  /**
   * Fita que contém a conta, da ponta 5' à 3' (segue as ligações com
   * sentido): tipo de cada conta e o tipo da conta pareada com ela (-1 = sem par).
   * Vazio se a conta está solta.
   */
  fita: { tipo: number; par: number }[];
  /** Posição da conta selecionada em `fita`. */
  posicao: number;
}

export class Renderizador {
  readonly camera = new Camera();
  private gl: WebGL2RenderingContext;
  private progE: WebGLProgram;
  private uE: Uniforms;
  private progL: WebGLProgram;
  private uL: Uniforms;
  private progM: WebGLProgram;
  private uM: Uniforms;
  private progR: WebGLProgram;
  private uR: Uniforms;
  private progC: WebGLProgram;
  private uC: Uniforms;
  private progCeu: WebGLProgram;
  private uCeu: Uniforms;
  private vao: WebGLVertexArrayObject;
  private vaoVazio: WebGLVertexArrayObject;
  private vaoLig: WebGLVertexArrayObject;
  private bufLig: WebGLBuffer;
  /** Dois conjuntos [x, y, z] de buffers: anterior e atual se alternam. */
  private posicoes: [WebGLBuffer, WebGLBuffer, WebGLBuffer][];
  private atual = 0;
  private bufTipo: WebGLBuffer;
  private bufEnergia: WebGLBuffer;
  private texCores: WebGLTexture;
  private n = 0;
  private epoca = -1;
  private chegada = 0;
  private intervalo = 1000 / 30;
  private ultimoQuadro = performance.now();
  private inicio = performance.now();
  /** Mundo: largura, altura, profundidade (0 em 2D). */
  private mundo = { w: 1, h: 1, d: 0 };
  /** Profundidade usada no desenho (mundos 2D ganham uma lâmina fina). */
  private dDesenho = 1;
  private cenario: Desenho[] = [];
  private arestas: { vao: WebGLVertexArrayObject; n: number } | null = null;
  private nivelAgua = -1e9;
  /** Frames anterior e atual (para interpolar na CPU: ligações e seleção). */
  private frameAnt: Frame | null = null;
  private frameAtual: Frame | null = null;
  /** Raio (unidades) e cor de cada tipo. */
  private raioTipo = new Float32Array(256).fill(RAIO_LIVRE);
  private corTipo = new Float32Array(256 * 3);
  private quimica: InfoQuimica | null = null;
  private clarao: { p: V3; t: number; caminho: Float32Array } | null = null;
  private vaoRaio: WebGLVertexArrayObject;
  private bufRaio: WebGLBuffer;
  /** Molécula selecionada (índice no frame atual), ou -1. */
  private sel = -1;
  private selTipo = -1;
  private selPos: V3 = [0, 0, 0];
  aoSelecionar: ((s: Selecao | null) => void) | null = null;

  constructor(private canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', { antialias: true, alpha: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('Este navegador não suporta WebGL2.');
    this.gl = gl;
    this.progE = compilar(gl, VS_ESFERAS, FS_ESFERAS);
    this.uE = uniforms(gl, this.progE);
    this.progL = compilar(gl, VS_LIGACOES, FS_LIGACOES);
    this.uL = uniforms(gl, this.progL);
    this.progM = compilar(gl, VS_MALHA, FS_MALHA);
    this.uM = uniforms(gl, this.progM);
    this.progR = compilar(gl, VS_LINHAS, FS_LINHAS);
    this.uR = uniforms(gl, this.progR);
    this.progC = compilar(gl, VS_CLARAO, FS_CLARAO);
    this.uC = uniforms(gl, this.progC);
    this.progCeu = compilar(gl, VS_CEU, FS_CEU);
    this.uCeu = uniforms(gl, this.progCeu);
    this.vao = gl.createVertexArray()!;
    this.vaoVazio = gl.createVertexArray()!;
    this.vaoLig = gl.createVertexArray()!;
    this.bufLig = gl.createBuffer()!;
    this.vaoRaio = gl.createVertexArray()!;
    this.bufRaio = gl.createBuffer()!;
    this.posicoes = [0, 1].map(() => [gl.createBuffer()!, gl.createBuffer()!, gl.createBuffer()!]) as [
      WebGLBuffer,
      WebGLBuffer,
      WebGLBuffer,
    ][];
    this.bufTipo = gl.createBuffer()!;
    this.bufEnergia = gl.createBuffer()!;
    this.texCores = gl.createTexture()!;
    this.definirQuimica(null);
    this.redimensionar();
  }

  definirMundo(largura: number, altura: number, profundidade: number) {
    const m = this.mundo;
    const mudou = largura !== m.w || altura !== m.h || profundidade !== m.d;
    this.mundo = { w: largura, h: altura, d: profundidade };
    this.dDesenho = profundidade > 0 ? profundidade : 2;
    this.camera.definirMundo(largura, altura, profundidade > 0 ? profundidade : 1);
    if (mudou) {
      this.camera.enquadrar(true);
      this.montarCenario();
    }
  }

  /** Cores e raios por espécie (ou a paleta do modo livre) e o cenário. */
  definirQuimica(q: InfoQuimica | null) {
    const gl = this.gl;
    this.quimica = q;
    const dados = new Uint8Array(256 * 4);
    const definir = (i: number, rgb: V3, raio: number) => {
      this.raioTipo[i] = raio;
      this.corTipo.set(rgb, i * 3);
      // Alfa = raio / 8 (o shader multiplica por 8); 0 marca partícula morta.
      dados.set([rgb[0] * 255, rgb[1] * 255, rgb[2] * 255, Math.max(1, Math.min(255, Math.round((raio / 8) * 255)))], i * 4);
    };
    if (q) q.especies.forEach((e, i) => definir(i, [e.cor[0] / 255, e.cor[1] / 255, e.cor[2] / 255], e.raio));
    else for (let i = 0; i < 255; i++) definir(i, corRgb(PALETA[i % PALETA.length]), RAIO_LIVRE);
    dados[255 * 4 + 3] = 0;
    gl.bindTexture(gl.TEXTURE_2D, this.texCores);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 256, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, dados);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.bindTexture(gl.TEXTURE_2D, null);
    this.montarCenario();
  }

  private criarMalha(m: Malha): { vao: WebGLVertexArrayObject; n: number } {
    const gl = this.gl;
    const vao = gl.createVertexArray()!;
    gl.bindVertexArray(vao);
    for (const [loc, dados] of [
      [0, m.pos],
      [1, m.nor],
    ] as const) {
      const b = gl.createBuffer()!;
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(dados), gl.STATIC_DRAW);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 3, gl.FLOAT, false, 0, 0);
    }
    gl.bindVertexArray(null);
    return { vao, n: m.pos.length / 3 };
  }

  /** Monta o cenário: chão, água, poças, argila, fontes e as arestas do aquário. */
  private montarCenario() {
    const gl = this.gl;
    const { w, h } = this.mundo;
    const d = this.dDesenho;
    const Y = (y: number) => h - y; // y do mundo (para baixo) -> desenho (para cima)
    this.cenario = [];
    const add = (m: Malha, cor: Desenho['cor'], extra: Partial<Desenho> = {}) => {
      if (!m.pos.length) return;
      const { vao, n } = this.criarMalha(m);
      this.cenario.push({ vao, n, cor, translucido: cor[3] < 1, ...extra });
    };
    // Chão do aquário (fundo do mar).
    const chao = new Malha();
    chao.quad([0, 0, d], [w, 0, d], [w, 0, 0], [0, 0, 0]);
    add(chao, [0.11, 0.11, 0.12, 1], { grade: Math.max(w, d) / 24 });

    const z = this.quimica?.zonas;
    const costa = z?.costa;
    this.nivelAgua = z && z.superficie > 0 ? Y(z.superficie) : -1e9;
    if (z && costa) {
      const sup = z.superficie;
      const pocaFundo = sup + costa.poca_profundidade;
      const argilaFundo = pocaFundo + costa.argila_espessura;
      // Argila: sedimento marrom sob as poças.
      const argila = new Malha();
      argila.caixa([0, Y(argilaFundo), 0], [costa.praia_largura, Y(pocaFundo), d]);
      add(argila, [0.5, 0.31, 0.16, 0.42]);
      // Poças: água rasa e quente da praia.
      const poca = new Malha();
      poca.caixa([0, Y(pocaFundo), 0], [costa.praia_largura, Y(sup), d]);
      add(poca, [0.15, 0.6, 0.6, 0.16]);
      // Fontes hidrotermais: chaminé de rocha e a coluna de água quente.
      for (const [fx, fz] of costa.fontes) {
        const fzz = this.mundo.d > 0 ? fz : d / 2;
        const rocha = new Malha();
        rocha.cilindro(fx, fzz, costa.fonte_largura * 0.3, costa.fonte_largura * 0.12, 0, costa.fonte_altura * 0.55, 14);
        add(rocha, [0.38, 0.27, 0.21, 1], { brilho: 0.15 });
        const calor = new Malha();
        calor.cilindro(fx, fzz, costa.fonte_largura * 0.5, costa.fonte_largura * 0.5, 0, costa.fonte_altura);
        add(calor, [0.95, 0.38, 0.12, 0.2], { brilho: 0.9 });
      }
      // Superfície da água (vista de cima e de baixo).
      const agua = new Malha();
      agua.quad([0, Y(sup), d], [w, Y(sup), d], [w, Y(sup), 0], [0, Y(sup), 0]);
      add(agua, [0.2, 0.45, 0.6, 0.16], { ondas: 1 });
      // Volume do mar: um tom azul muito leve nas paredes, para ver onde é água.
      const mar = new Malha();
      mar.caixa([0, 0, 0], [w, Y(sup), d]);
      add(mar, [0.05, 0.25, 0.45, 0.035]);
    }

    // Arestas do aquário.
    const L: number[] = [];
    const cantos = (x: number, y: number, zz: number): V3 => [x * w, y * h, zz * d];
    for (const [a, b] of [
      [[0, 0, 0], [1, 0, 0]], [[0, 1, 0], [1, 1, 0]], [[0, 0, 1], [1, 0, 1]], [[0, 1, 1], [1, 1, 1]],
      [[0, 0, 0], [0, 1, 0]], [[1, 0, 0], [1, 1, 0]], [[0, 0, 1], [0, 1, 1]], [[1, 0, 1], [1, 1, 1]],
      [[0, 0, 0], [0, 0, 1]], [[1, 0, 0], [1, 0, 1]], [[0, 1, 0], [0, 1, 1]], [[1, 1, 0], [1, 1, 1]],
    ] as [V3, V3][]) {
      L.push(...cantos(...a), ...cantos(...b));
    }
    if (z && costa) {
      // Linha d'água nas paredes.
      const ys = Y(z.superficie);
      L.push(0, ys, 0, w, ys, 0, w, ys, 0, w, ys, d, w, ys, d, 0, ys, d, 0, ys, d, 0, ys, 0);
    }
    const vao = gl.createVertexArray()!;
    gl.bindVertexArray(vao);
    const b = gl.createBuffer()!;
    gl.bindBuffer(gl.ARRAY_BUFFER, b);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(L), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
    this.arestas = { vao, n: L.length / 3 };
  }

  /** Mostra o clarão de um raio em (x, y, z) do mundo. */
  raio(x: number, y: number, z: number) {
    const { h } = this.mundo;
    const p: V3 = [x, h - y, this.mundo.d > 0 ? z : this.dDesenho / 2];
    // Caminho em zigue-zague do topo do aquário até o ponto.
    const pts: number[] = [];
    let ant: V3 = [p[0] + (Math.random() - 0.5) * 30, h, p[2] + (Math.random() - 0.5) * 30];
    const passos = 9;
    for (let k = 1; k <= passos; k++) {
      const t = k / passos;
      const prox: V3 =
        k === passos
          ? p
          : [
              ant[0] + (p[0] - ant[0]) / (passos - k + 1) + (Math.random() - 0.5) * 10,
              h + (p[1] - h) * t,
              ant[2] + (p[2] - ant[2]) / (passos - k + 1) + (Math.random() - 0.5) * 10,
            ];
      pts.push(...ant, ...prox);
      ant = prox;
    }
    this.clarao = { p, t: performance.now(), caminho: new Float32Array(pts) };
    const gl = this.gl;
    gl.bindVertexArray(this.vaoRaio);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufRaio);
    gl.bufferData(gl.ARRAY_BUFFER, this.clarao.caminho, gl.DYNAMIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
  }

  enquadrar() {
    this.camera.enquadrar();
  }

  redimensionar() {
    const dpr = Math.min(devicePixelRatio || 1, 2);
    this.canvas.width = Math.round(innerWidth * dpr);
    this.canvas.height = Math.round(innerHeight * dpr);
    this.canvas.style.width = innerWidth + 'px';
    this.canvas.style.height = innerHeight + 'px';
  }

  private enviar(buf: WebGLBuffer, dados: ArrayBufferView) {
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, dados, gl.STREAM_DRAW);
  }

  receberFrame(f: Frame) {
    const agora = performance.now();
    const salto = f.epoca !== this.epoca || f.n !== this.n;
    if (!salto) {
      // Estimativa suave do intervalo entre frames, para a interpolação.
      const dt = Math.min(Math.max(agora - this.chegada, 5), 250);
      this.intervalo = this.intervalo * 0.8 + dt * 0.2;
    }
    this.chegada = agora;
    const novo = salto ? this.atual : 1 - this.atual;
    const cols = [f.x, f.y, f.z];
    cols.forEach((c, k) => this.enviar(this.posicoes[novo][k], c));
    if (salto) cols.forEach((c, k) => this.enviar(this.posicoes[1 - novo][k], c));
    this.atual = novo;
    this.enviar(this.bufTipo, f.tipo);
    this.enviar(this.bufEnergia, f.energia);
    this.frameAnt = salto ? f : this.frameAtual;
    this.frameAtual = f;
    if (salto && this.sel >= 0) this.reencontrarSelecao(f);
    this.n = f.n;
    this.epoca = f.epoca;
    this.configurarVao();
    if (this.sel >= 0) this.publicarSelecao();
  }

  private configurarVao() {
    const gl = this.gl;
    gl.bindVertexArray(this.vao);
    const ant = this.posicoes[1 - this.atual];
    const cur = this.posicoes[this.atual];
    [...ant, ...cur].forEach((b, loc) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, b);
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 1, gl.UNSIGNED_SHORT, true, 0, 0);
      gl.vertexAttribDivisor(loc, 1);
    });
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufTipo);
    gl.enableVertexAttribArray(6);
    gl.vertexAttribIPointer(6, 1, gl.UNSIGNED_BYTE, 0, 0);
    gl.vertexAttribDivisor(6, 1);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufEnergia);
    gl.enableVertexAttribArray(7);
    gl.vertexAttribPointer(7, 1, gl.UNSIGNED_BYTE, true, 0, 0);
    gl.vertexAttribDivisor(7, 1);
    gl.bindVertexArray(null);
  }

  /** Posição de desenho da partícula `i`, interpolada. */
  private posicao(i: number, alfa: number): V3 {
    const f = this.frameAtual!;
    const a = this.frameAnt ?? f;
    const { w, h } = this.mundo;
    const d = this.dDesenho;
    const q = (ca: Uint16Array, cb: Uint16Array) => {
      const va = ca[i] / 65535;
      const vb = cb[i] / 65535;
      return Math.abs(vb - va) > 0.05 ? vb : va + (vb - va) * alfa;
    };
    const ok = a.n === f.n;
    const x = ok ? q(a.x, f.x) : f.x[i] / 65535;
    const y = ok ? q(a.y, f.y) : f.y[i] / 65535;
    const z = this.mundo.d > 0 ? (ok ? q(a.z, f.z) : f.z[i] / 65535) : 0.5;
    return [x * w, (1 - y) * h, z * d];
  }

  private alfa(agora: number) {
    return Math.min(Math.max((agora - this.chegada) / this.intervalo, 0), 1);
  }

  /**
   * Molécula sob o pixel (sx, sy), ou -1. Teste de raio contra esferas um
   * pouco maiores que as desenhadas (mais fácil de acertar).
   */
  escolher(sx: number, sy: number): number {
    const f = this.frameAtual;
    if (!f) return -1;
    const { origem, dir } = this.camera.raio(sx, sy, innerWidth, innerHeight);
    const alfa = this.alfa(performance.now());
    const escala = this.escalaEsferas();
    const pxParaMundo = (2 * Math.tan(FOV / 2)) / innerHeight;
    let melhor = -1;
    let melhorT = Infinity;
    for (let i = 0; i < f.n; i++) {
      const t = f.tipo[i];
      if (t === 255) continue;
      const c = this.posicao(i, alfa);
      const oc: V3 = [c[0] - origem[0], c[1] - origem[1], c[2] - origem[2]];
      const tc = oc[0] * dir[0] + oc[1] * dir[1] + oc[2] * dir[2];
      if (tc <= 0 || tc > melhorT) continue;
      const d2 = oc[0] * oc[0] + oc[1] * oc[1] + oc[2] * oc[2] - tc * tc;
      const r = Math.max(this.raioTipo[t] * escala, 4 * tc * pxParaMundo) * 1.3;
      if (d2 < r * r) {
        melhorT = tc;
        melhor = i;
      }
    }
    return melhor;
  }

  /** Ponto do mundo (y para baixo) na direção do pixel: a molécula ou um ponto à frente. */
  pontoNoMundo(sx: number, sy: number): V3 {
    const i = this.escolher(sx, sy);
    const { w, h } = this.mundo;
    let p: V3;
    if (i >= 0) p = this.posicao(i, this.alfa(performance.now()));
    else {
      const { origem, dir } = this.camera.raio(sx, sy, innerWidth, innerHeight);
      const t = this.camera.distancia;
      p = [origem[0] + dir[0] * t, origem[1] + dir[1] * t, origem[2] + dir[2] * t];
    }
    const lim = (v: number, m: number) => Math.min(Math.max(v, 0), m);
    return [lim(p[0], w), lim(h - p[1], h), this.mundo.d > 0 ? lim(p[2], this.mundo.d) : 0];
  }

  /** Seleciona a molécula `i` (ou nenhuma com -1). */
  selecionar(i: number) {
    const f = this.frameAtual;
    this.sel = f && i >= 0 && i < f.n ? i : -1;
    if (this.sel >= 0) {
      this.selTipo = f!.tipo[this.sel];
      this.selPos = this.posicao(this.sel, 1);
    } else this.camera.seguir = null;
    this.publicarSelecao();
  }

  temSelecao(): boolean {
    return this.sel >= 0;
  }

  /** Aproxima e passa a seguir a molécula selecionada. */
  focarSelecao() {
    if (this.sel < 0) return;
    const r = this.raioTipo[this.selTipo] ?? RAIO_LIVRE;
    this.camera.focar(this.posicao(this.sel, 1), Math.max(r * 14, 18));
    this.camera.seguir = () => (this.sel >= 0 ? this.posicao(this.sel, this.alfa(performance.now())) : null);
  }

  /** Depois de nascimentos e mortes, os índices mudam: acha a mesma molécula de novo. */
  private reencontrarSelecao(f: Frame) {
    const ant = this.selPos;
    let melhor = -1;
    let melhorD = Infinity;
    const { w, h } = this.mundo;
    const d = this.dDesenho;
    for (let i = 0; i < f.n; i++) {
      if (f.tipo[i] !== this.selTipo) continue;
      const p: V3 = [(f.x[i] / 65535) * w, (1 - f.y[i] / 65535) * h, this.mundo.d > 0 ? (f.z[i] / 65535) * d : d / 2];
      const dd = (p[0] - ant[0]) ** 2 + (p[1] - ant[1]) ** 2 + (p[2] - ant[2]) ** 2;
      if (dd < melhorD) {
        melhorD = dd;
        melhor = i;
      }
    }
    // Longe demais: a molécula reagiu e virou outra coisa.
    this.sel = melhorD < 25 ? melhor : -1;
    if (this.sel < 0) this.camera.seguir = null;
  }

  private publicarSelecao() {
    const f = this.frameAtual;
    if (!this.aoSelecionar) return;
    if (this.sel < 0 || !f) {
      this.aoSelecionar(null);
      return;
    }
    const p = this.posicao(this.sel, 1);
    this.selPos = p;
    this.aoSelecionar({
      indice: this.sel,
      tipo: f.tipo[this.sel],
      x: p[0],
      y: this.mundo.h - p[1],
      z: this.mundo.d > 0 ? p[2] : 0,
      tamanho: this.tamanhoMolecula(this.sel, f),
      ...this.fita(this.sel, f),
    });
  }

  /** Fita linear que contém `i`, de 5' a 3', com o parceiro de cada conta. */
  private fita(i: number, f: Frame): { fita: { tipo: number; par: number }[]; posicao: number } {
    const l = f.ligacoes;
    const seguinte = new Map<number, number>();
    const anterior = new Map<number, number>();
    for (let k = 0; k < l.length; k += 2) {
      seguinte.set(l[k], l[k + 1]);
      anterior.set(l[k + 1], l[k]);
    }
    if (!seguinte.has(i) && !anterior.has(i)) return { fita: [], posicao: 0 };
    const par = new Map<number, number>();
    for (let k = 0; k < f.pares.length; k += 2) {
      par.set(f.pares[k], f.pares[k + 1]);
      par.set(f.pares[k + 1], f.pares[k]);
    }
    // Volta até a ponta 5' (com limite, para não girar em anéis).
    let ini = i;
    for (let passos = 0; anterior.has(ini) && passos < 4096; passos++) {
      ini = anterior.get(ini)!;
      if (ini === i) break;
    }
    const fita: { tipo: number; par: number }[] = [];
    let posicao = 0;
    for (let k: number | undefined = ini; k !== undefined && fita.length < 4096; k = seguinte.get(k)) {
      if (k === i) posicao = fita.length;
      const p = par.get(k);
      fita.push({ tipo: f.tipo[k], par: p === undefined ? -1 : f.tipo[p] });
      if (seguinte.get(k) === ini) break;
    }
    return { fita, posicao };
  }

  /** Quantas contas tem a molécula de `i` (seguindo as ligações). */
  private tamanhoMolecula(i: number, f: Frame): number {
    const l = f.ligacoes;
    if (!l.length) return 1;
    const vizinhos = new Map<number, number[]>();
    for (let k = 0; k < l.length; k += 2) {
      const [a, b] = [l[k], l[k + 1]];
      (vizinhos.get(a) ?? vizinhos.set(a, []).get(a)!).push(b);
      (vizinhos.get(b) ?? vizinhos.set(b, []).get(b)!).push(a);
    }
    const vistos = new Set([i]);
    const fila = [i];
    while (fila.length) for (const v of vizinhos.get(fila.pop()!) ?? []) if (!vistos.has(v)) (vistos.add(v), fila.push(v));
    return vistos.size;
  }

  /** As esferas encolhem quando a câmera chega perto: ficam como "bola e vareta". */
  private escalaEsferas() {
    const dist = this.camera.distancia;
    const t = Math.min(Math.max((dist - 25) / 250, 0), 1);
    return 0.55 + 0.45 * t;
  }

  /** Desenha um quadro. */
  desenhar(dt: number) {
    const gl = this.gl;
    const agora = performance.now();
    this.camera.atualizar(Math.min((agora - this.ultimoQuadro) / 1000, 0.1) || dt);
    this.ultimoQuadro = agora;
    const tela: [number, number] = [this.canvas.width, this.canvas.height];
    const { projVisao, olho, dir, cima } = this.camera.matrizes(tela[0], tela[1]);
    const tempo = (agora - this.inicio) / 1000;
    const debaixo = olho[1] < this.nivelAgua;
    const densNevoa = 0.45 / Math.max(this.camera.diagonal, 1);

    gl.viewport(0, 0, tela[0], tela[1]);
    gl.disable(gl.BLEND);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    gl.clearColor(0, 0, 0, 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    // Fundo: céu escuro ou o azul do fundo do mar.
    gl.depthMask(false);
    gl.useProgram(this.progCeu);
    gl.bindVertexArray(this.vaoVazio);
    if (debaixo) {
      gl.uniform3f(this.uCeu.u_baixo, 0.0, 0.02, 0.05);
      gl.uniform3f(this.uCeu.u_alto, 0.02, 0.08, 0.14);
    } else {
      gl.uniform3f(this.uCeu.u_baixo, ...NEVOA_AR);
      gl.uniform3f(this.uCeu.u_alto, 0.01, 0.012, 0.03);
    }
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    gl.depthMask(true);

    const comuns = (u: Uniforms) => {
      gl.uniformMatrix4fv(u.u_pv, false, projVisao);
      if (u.u_olho) gl.uniform3f(u.u_olho, ...olho);
      if (u.u_nivelAgua) gl.uniform1f(u.u_nivelAgua, this.nivelAgua);
      if (u.u_densNevoa) gl.uniform1f(u.u_densNevoa, densNevoa);
      if (u.u_tempo) gl.uniform1f(u.u_tempo, tempo);
      if (u.u_dir) gl.uniform3f(u.u_dir, ...dir);
      if (u.u_cima) gl.uniform3f(u.u_cima, ...cima);
    };

    // Cenário opaco.
    gl.useProgram(this.progM);
    comuns(this.uM);
    const malha = (m: Desenho) => {
      gl.uniform4f(this.uM.u_cor, ...m.cor);
      gl.uniform1f(this.uM.u_brilho, m.brilho ?? 0);
      gl.uniform1f(this.uM.u_grade, m.grade ?? 0);
      gl.uniform1f(this.uM.u_ondas, m.ondas ?? 0);
      gl.bindVertexArray(m.vao);
      gl.drawArrays(gl.TRIANGLES, 0, m.n);
    };
    for (const m of this.cenario) if (!m.translucido) malha(m);

    const pxParaMundo = (2 * Math.tan(FOV / 2)) / tela[1];
    const dpr = tela[1] / innerHeight;
    const alfa = this.alfa(agora);
    if (this.n > 0) {
      gl.useProgram(this.progE);
      comuns(this.uE);
      gl.bindVertexArray(this.vao);
      gl.uniform3f(this.uE.u_mundo, this.mundo.w, this.mundo.h, this.dDesenho);
      gl.uniform1f(this.uE.u_alfa, alfa);
      gl.uniform1f(this.uE.u_escala, this.escalaEsferas());
      gl.uniform1f(this.uE.u_minPx, 1.7 * dpr);
      gl.uniform1f(this.uE.u_pxParaMundo, pxParaMundo);
      gl.uniform1i(this.uE.u_selecionada, this.sel);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, this.texCores);
      gl.uniform1i(this.uE.u_cores, 0);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, this.n);
      this.desenharLigacoes(alfa, pxParaMundo, dpr, comuns);
    }

    // Cenário translúcido (água, poças, argila, calor das fontes): por cima
    // das moléculas, sem gravar profundidade. Faces de trás antes das da frente.
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.depthMask(false);
    gl.useProgram(this.progM);
    comuns(this.uM);
    gl.enable(gl.CULL_FACE);
    for (const face of [gl.FRONT, gl.BACK]) {
      gl.cullFace(face);
      for (const m of this.cenario) if (m.translucido && !m.ondas) malha(m);
    }
    gl.disable(gl.CULL_FACE);
    for (const m of this.cenario) if (m.ondas) malha(m);

    if (this.arestas) {
      gl.useProgram(this.progR);
      comuns(this.uR);
      gl.uniform4f(this.uR.u_cor, 0.5, 0.6, 0.75, 0.22);
      gl.bindVertexArray(this.arestas.vao);
      gl.drawArrays(gl.LINES, 0, this.arestas.n);
    }

    const c = this.clarao;
    if (c) {
      const forca = 1 - (agora - c.t) / 450;
      if (forca <= 0) this.clarao = null;
      else {
        gl.blendFunc(gl.ONE, gl.ONE);
        gl.useProgram(this.progR);
        comuns(this.uR);
        gl.uniform4f(this.uR.u_cor, 0.8, 0.85, 1.0, Math.min(1, forca * 1.5));
        gl.bindVertexArray(this.vaoRaio);
        gl.drawArrays(gl.LINES, 0, c.caminho.length / 3);
        gl.useProgram(this.progC);
        comuns(this.uC);
        gl.uniform3f(this.uC.u_centro, ...c.p);
        gl.uniform1f(this.uC.u_raio, 45);
        gl.uniform3f(this.uC.u_cor, 0.75, 0.8, 1.0);
        gl.uniform1f(this.uC.u_forca, forca * 0.9);
        gl.bindVertexArray(this.vaoVazio);
        gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      }
    }
    gl.depthMask(true);
    gl.disable(gl.BLEND);
    gl.bindVertexArray(null);
  }

  /** Ligações: as pontas são interpoladas na CPU (são poucas) e viram instâncias. */
  private desenharLigacoes(alfa: number, pxParaMundo: number, dpr: number, comuns: (u: Uniforms) => void) {
    const f = this.frameAtual;
    if (!f) return;
    this.desenharSegmentos(f.ligacoes, null, 0.32, alfa, pxParaMundo, dpr, comuns);
    // Pares de bases (pontes de hidrogênio): finos e claros, entre as fitas.
    this.desenharSegmentos(f.pares, [0.85, 0.95, 1.0], 0.14, alfa, pxParaMundo, dpr, comuns);
  }

  /** Segmentos entre partículas, na cor média das pontas ou numa cor fixa. */
  private desenharSegmentos(
    l: Uint32Array,
    cor: [number, number, number] | null,
    largura: number,
    alfa: number,
    pxParaMundo: number,
    dpr: number,
    comuns: (u: Uniforms) => void,
  ) {
    const f = this.frameAtual;
    if (!f || !l.length) return;
    const gl = this.gl;
    const m = l.length / 2;
    const dados = new Float32Array(m * 9);
    let k = 0;
    for (let j = 0; j < l.length; j += 2) {
      const a = l[j];
      const b = l[j + 1];
      if (a >= f.n || b >= f.n) continue;
      const pa = this.posicao(a, alfa);
      const pb = this.posicao(b, alfa);
      // Ligação que atravessa uma borda que dá a volta: não desenha.
      if (Math.abs(pa[0] - pb[0]) > 30 || Math.abs(pa[1] - pb[1]) > 30 || Math.abs(pa[2] - pb[2]) > 30) continue;
      const ta = f.tipo[a] * 3;
      const tb = f.tipo[b] * 3;
      dados.set(pa, k);
      dados.set(pb, k + 3);
      if (cor) {
        dados.set(cor, k + 6);
      } else {
        dados[k + 6] = (this.corTipo[ta] + this.corTipo[tb]) / 2;
        dados[k + 7] = (this.corTipo[ta + 1] + this.corTipo[tb + 1]) / 2;
        dados[k + 8] = (this.corTipo[ta + 2] + this.corTipo[tb + 2]) / 2;
      }
      k += 9;
    }
    gl.useProgram(this.progL);
    comuns(this.uL);
    gl.bindVertexArray(this.vaoLig);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.bufLig);
    gl.bufferData(gl.ARRAY_BUFFER, dados.subarray(0, k), gl.STREAM_DRAW);
    for (let loc = 0; loc < 3; loc++) {
      gl.enableVertexAttribArray(loc);
      gl.vertexAttribPointer(loc, 3, gl.FLOAT, false, 36, loc * 12);
      gl.vertexAttribDivisor(loc, 1);
    }
    gl.uniform1f(this.uL.u_largura, largura * this.escalaEsferas());
    gl.uniform1f(this.uL.u_minPx, 0.6 * dpr);
    gl.uniform1f(this.uL.u_pxParaMundo, pxParaMundo);
    gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, k / 9);
  }
}
