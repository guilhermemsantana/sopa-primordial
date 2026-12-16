import { defineConfig } from 'vite';
import preact from '@preact/preset-vite';

// Em desenvolvimento (`npm run dev`), o Vite serve a interface com hot reload
// na porta 5173 e repassa o WebSocket para o servidor Rust na 7878.
export default defineConfig({
  plugins: [preact()],
  server: {
    port: 5173,
    proxy: {
      '/ws': { target: 'ws://127.0.0.1:7878', ws: true },
    },
  },
  build: {
    target: 'safari15',
    outDir: 'dist',
    emptyOutDir: true,
  },
});
