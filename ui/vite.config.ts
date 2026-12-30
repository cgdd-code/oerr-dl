import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// Tauri erwartet einen festen Port und keine automatische Browser-Öffnung.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
    // Die Anleitung liegt in ../docs.
    fs: { allow: ['..'] },
    watch: { ignored: ['**/src-tauri/**', '**/target/**'] },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    target: 'es2022',
    sourcemap: false,
  },
})
