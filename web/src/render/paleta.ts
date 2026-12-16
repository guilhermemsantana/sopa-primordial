/** Cores dos tipos de partícula (índice = tipo). Também usadas na legenda. */
export const PALETA: string[] = [
  '#59f0c8', '#ff6b6b', '#ffd166', '#4dabf7', '#c77dff', '#ff9f43',
  '#a9e34b', '#f783ac', '#66d9e8', '#e599f7', '#ffa8a8', '#fab005',
  '#74c0fc', '#8ce99a', '#ffc078', '#b197fc',
];

export function corRgb(hex: string): [number, number, number] {
  const v = parseInt(hex.slice(1), 16);
  return [((v >> 16) & 255) / 255, ((v >> 8) & 255) / 255, (v & 255) / 255];
}
