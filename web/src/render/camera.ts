/**
 * Câmera 3D livre: orbita em volta de um pivô, aproxima e afasta, voa em
 * qualquer direção e pode seguir uma molécula.
 *
 * Espaço de desenho: x para a direita, y para cima (o y do mundo cresce para
 * baixo, então o desenho usa altura - y) e z para a frente do aquário.
 * Os valores "alvo" recebem a entrada e os atuais se aproximam a cada quadro.
 */

import { type V3, cross, escala, perspectiva, soma, sub, unit, visao, multiplicar, norma } from './mat';

export const FOV = (50 * Math.PI) / 180;

interface Pose {
  pivo: V3;
  dist: number;
  /** Giro em volta do eixo vertical (rad). */
  yaw: number;
  /** Inclinação (rad), positivo = olhando para baixo. */
  pitch: number;
}

const LIMITE_PITCH = Math.PI / 2 - 0.02;

export class Camera {
  private atual: Pose = { pivo: [0, 0, 0], dist: 100, yaw: 0, pitch: 0.3 };
  private alvo: Pose = { pivo: [0, 0, 0], dist: 100, yaw: 0, pitch: 0.3 };
  /** Tamanho do mundo em unidades de desenho (largura, altura, profundidade). */
  private mundo: V3 = [1, 1, 1];
  /** Ponto que a câmera segue (molécula selecionada), se houver. */
  seguir: (() => V3 | null) | null = null;

  definirMundo(w: number, h: number, d: number) {
    this.mundo = [w, h, Math.max(d, 1)];
  }

  get diagonal() {
    return norma(this.mundo);
  }

  /** Vista de 3/4 que mostra o aquário inteiro. */
  enquadrar(imediato = false) {
    const [w, h, d] = this.mundo;
    const plano = d <= 1;
    this.alvo = {
      pivo: [w / 2, h / 2, d / 2],
      dist: (plano ? Math.max(w, h) * 0.95 : this.diagonal * 1.05) / Math.tan(FOV / 2) / 2,
      yaw: plano ? 0 : -0.55,
      pitch: plano ? 0 : 0.42,
    };
    this.seguir = null;
    if (imediato) this.atual = structuredClone(this.alvo);
  }

  /** Base da câmera (frente, direita, cima) para uma pose. */
  static base(p: Pose): { frente: V3; dir: V3; cima: V3 } {
    const cp = Math.cos(p.pitch);
    // yaw 0 olha para -z (da frente do aquário para o fundo).
    const frente: V3 = [Math.sin(p.yaw) * cp, -Math.sin(p.pitch), -Math.cos(p.yaw) * cp];
    const dir = unit(cross(frente, [0, 1, 0]));
    const cima = cross(dir, frente);
    return { frente, dir, cima };
  }

  get olho(): V3 {
    const { frente } = Camera.base(this.atual);
    return sub(this.atual.pivo, escala(frente, this.atual.dist));
  }

  get distancia() {
    return this.atual.dist;
  }

  /** Gira em volta do pivô (dx, dy em pixels). */
  orbitar(dx: number, dy: number) {
    this.alvo.yaw += dx * 0.006;
    this.alvo.pitch = Math.min(Math.max(this.alvo.pitch + dy * 0.006, -LIMITE_PITCH), LIMITE_PITCH);
  }

  /** Arrasta o pivô no plano da tela (dx, dy em pixels; `alturaTela` em pixels). */
  deslizar(dx: number, dy: number, alturaTela: number) {
    const { dir, cima } = Camera.base(this.alvo);
    const k = (2 * this.alvo.dist * Math.tan(FOV / 2)) / alturaTela;
    const d = soma(escala(dir, -dx * k), escala(cima, dy * k));
    this.alvo.pivo = soma(this.alvo.pivo, d);
    this.atual.pivo = soma(this.atual.pivo, d);
    this.seguir = null;
  }

  /**
   * Aproxima (fator > 1) ou afasta, puxando o pivô em direção ao ponto sob o
   * cursor: dá para "mergulhar" em qualquer molécula.
   */
  zoom(fator: number, raio: { origem: V3; dir: V3 } | null) {
    const antes = this.alvo.dist;
    const depois = Math.min(Math.max(antes / fator, 0.5), this.diagonal * 4);
    if (raio && fator > 1 && !this.seguir) {
      // O ponto na direção do cursor, à distância do pivô, se aproxima junto.
      const p = soma(raio.origem, escala(raio.dir, antes));
      const t = 1 - depois / antes;
      this.alvo.pivo = soma(this.alvo.pivo, escala(sub(p, this.alvo.pivo), t));
    }
    this.alvo.dist = depois;
  }

  /** Voo livre: (lado, cima, frente) em unidades por segundo × dt. */
  voar(lado: number, cima: number, frente: number, dt: number) {
    if (!lado && !cima && !frente) return;
    const b = Camera.base(this.alvo);
    // A velocidade acompanha a distância: devagar perto das moléculas.
    const v = Math.max(this.alvo.dist, 5) * 1.2 * dt;
    let d = soma(escala(b.dir, lado * v), escala(b.frente, frente * v));
    d = soma(d, [0, cima * v, 0]);
    this.alvo.pivo = soma(this.alvo.pivo, d);
    this.atual.pivo = soma(this.atual.pivo, d);
    this.seguir = null;
  }

  /** Centraliza num ponto e aproxima até `dist`. */
  focar(p: V3, dist: number) {
    this.alvo.pivo = p;
    this.alvo.dist = dist;
  }

  /** Raio (origem, direção) que passa pelo pixel (sx, sy) da tela. */
  raio(sx: number, sy: number, largura: number, altura: number): { origem: V3; dir: V3 } {
    const { frente, dir, cima } = Camera.base(this.atual);
    const t = Math.tan(FOV / 2);
    const nx = ((sx / largura) * 2 - 1) * t * (largura / altura);
    const ny = (1 - (sy / altura) * 2) * t;
    return { origem: this.olho, dir: unit(soma(frente, soma(escala(dir, nx), escala(cima, ny)))) };
  }

  /** Aproxima os valores atuais dos alvos. `dt` em segundos. */
  atualizar(dt: number) {
    const s = this.seguir?.();
    if (s) this.alvo.pivo = s;
    else if (this.seguir) this.seguir = null;
    // O ponto central fica dentro do aquário (com folga): não dá para se perder no vazio.
    const folga = this.diagonal * 0.15;
    this.alvo.pivo = this.alvo.pivo.map((v, k) => Math.min(Math.max(v, -folga), this.mundo[k] + folga)) as V3;
    const k = 1 - Math.exp(-dt * 12);
    const a = this.atual;
    const b = this.alvo;
    a.pivo = soma(a.pivo, escala(sub(b.pivo, a.pivo), k));
    // Distância em escala logarítmica: o zoom fica uniforme de longe e de perto.
    a.dist = Math.exp(Math.log(a.dist) + (Math.log(b.dist) - Math.log(a.dist)) * k);
    a.yaw += (b.yaw - a.yaw) * k;
    a.pitch += (b.pitch - a.pitch) * k;
  }

  /** Matrizes de projeção × visão para a tela atual. */
  matrizes(largura: number, altura: number) {
    const { frente, dir, cima } = Camera.base(this.atual);
    const olho = this.olho;
    const perto = Math.min(Math.max(this.atual.dist * 0.01, 0.05), 5);
    const longe = this.atual.dist + this.diagonal * 3;
    const proj = perspectiva(FOV, largura / altura, perto, longe);
    const v = visao(olho, dir, cima, frente);
    return { projVisao: multiplicar(proj, v), olho, dir, cima, frente };
  }
}
