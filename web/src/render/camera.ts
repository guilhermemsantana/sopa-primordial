/**
 * Câmera 2D com zoom e pan suaves.
 *
 * `ppu` = pixels CSS por unidade do mundo. Os valores "alvo" recebem a entrada
 * do usuário e os valores atuais se aproximam deles a cada quadro.
 */
export class Camera {
  cx = 0;
  cy = 0;
  ppu = 1;
  private alvo = { cx: 0, cy: 0, ppu: 1 };
  /** `ppu` do enquadramento (zoom 1): base para encolher as bolinhas no zoom. */
  ppuBase = 1;
  /** Tamanho do mundo e em que eixos ele dá a volta. */
  private mundo = { w: 1, h: 1, toroX: true, toroY: true };

  definirMundo(w: number, h: number, toroX: boolean, toroY: boolean) {
    this.mundo = { w, h, toroX, toroY };
  }

  /**
   * Enquadra o mundo. Com paredes, o mundo inteiro cabe na tela; no toro, o
   * mundo preenche a tela (ele continua nas bordas, então não há "fora").
   */
  enquadrar(larguraTela: number, alturaTela: number, imediato = false) {
    const { w, h, toroX, toroY } = this.mundo;
    // Toro nos dois eixos: preenche a tela. Só em x (a costa): a altura cabe
    // inteira e as laterais se repetem. Paredes: o mundo inteiro cabe.
    const ppu =
      toroX && toroY
        ? Math.max(larguraTela / w, alturaTela / h)
        : toroX
          ? (alturaTela / h) * 0.92
          : Math.min(larguraTela / w, alturaTela / h) * 0.95;
    this.alvo = { cx: w / 2, cy: h / 2, ppu };
    this.ppuBase = ppu;
    if (imediato) Object.assign(this, this.alvo);
  }

  /** Converte um ponto da tela (px CSS) para o mundo, usando os valores alvo. */
  telaParaMundo(sx: number, sy: number, larguraTela: number, alturaTela: number) {
    const a = this.alvo;
    return { x: a.cx + (sx - larguraTela / 2) / a.ppu, y: a.cy + (sy - alturaTela / 2) / a.ppu };
  }

  /** Zoom mantendo fixo o ponto do mundo sob o cursor. */
  zoom(fator: number, sx: number, sy: number, larguraTela: number, alturaTela: number) {
    const p = this.telaParaMundo(sx, sy, larguraTela, alturaTela);
    const minimo = Math.min(larguraTela / this.mundo.w, alturaTela / this.mundo.h) * 0.25;
    const ppu = Math.min(Math.max(this.alvo.ppu * fator, minimo), 60);
    this.alvo.ppu = ppu;
    this.alvo.cx = p.x - (sx - larguraTela / 2) / ppu;
    this.alvo.cy = p.y - (sy - alturaTela / 2) / ppu;
  }

  /** Move a câmera por um deslocamento em pixels de tela. */
  arrastar(dx: number, dy: number) {
    this.alvo.cx -= dx / this.alvo.ppu;
    this.alvo.cy -= dy / this.alvo.ppu;
    // Arrastar é direto (sem atraso), só o zoom é suavizado.
    this.cx -= dx / this.alvo.ppu;
    this.cy -= dy / this.alvo.ppu;
  }

  /** Aproxima os valores atuais dos alvos. `dt` em segundos. */
  atualizar(dt: number) {
    const k = 1 - Math.exp(-dt * 14);
    this.ppu += (this.alvo.ppu - this.ppu) * k;
    this.cx += (this.alvo.cx - this.cx) * k;
    this.cy += (this.alvo.cy - this.cy) * k;
    // Mantém o centro dentro do mundo nos eixos que dão a volta.
    const { w, h, toroX, toroY } = this.mundo;
    if (toroX) {
      const ox = Math.floor(this.cx / w) * w;
      this.cx -= ox;
      this.alvo.cx -= ox;
    }
    if (toroY) {
      const oy = Math.floor(this.cy / h) * h;
      this.cy -= oy;
      this.alvo.cy -= oy;
    }
  }
}
