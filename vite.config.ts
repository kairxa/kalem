/// <reference types="vitest/config" />
import { readdirSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { svelteTesting } from '@testing-library/svelte/vite';

function pdfStandardFonts(): Plugin {
  let dir = resolve('node_modules/pdfjs-dist/standard_fonts');
  const prefix = '/pdfjs/standard_fonts/';
  const files = () => readdirSync(dir).filter((f) => /^[\w.-]+$/.test(f));
  return {
    name: 'kalem-pdf-standard-fonts',
    configResolved(config) {
      dir = resolve(config.root, 'node_modules/pdfjs-dist/standard_fonts');
    },
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const path = (req.url ?? '').split('?')[0];
        if (!path.startsWith(prefix)) return next();
        const name = decodeURIComponent(path.slice(prefix.length));
        if (!files().includes(name)) return next();
        res.setHeader('Content-Type', 'application/octet-stream');
        res.end(readFileSync(resolve(dir, name)));
      });
    },
    generateBundle() {
      for (const name of files()) this.emitFile({ type: 'asset', fileName: `pdfjs/standard_fonts/${name}`, source: readFileSync(resolve(dir, name)) });
    },
  };
}

const AI = process.env.KALEM_AI === '1';
const aiAlias = {
  '$kalem-ai': resolve(AI ? 'src/lib/ai/hooks.ts' : 'src/lib/ai-off/hooks.ts'),
  '$kalem-ai-mock': resolve(AI ? 'src/dev/mock-ai.ts' : 'src/dev/mock-ai-off.ts'),
};

export default defineConfig({
  resolve: { alias: aiAlias },
  plugins: [svelte(), svelteTesting(), pdfStandardFonts()],
  clearScreen: false,
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**', '**/crates/**', '**/test-results/**', '**/playwright-report/**', '**/dist/**', '**/dist-ai/**', '**/dist-e2e*/**', '**/src/lib/ipc/types/**'],
    },
  },
  optimizeDeps: { include: ['pdfjs-dist'] },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    outDir: AI ? 'dist-ai' : 'dist',
    target: 'es2022',
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
  },
});
