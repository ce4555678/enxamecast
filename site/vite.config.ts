import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// https://vite.dev/config/
export default defineConfig({
  // Caminhos relativos: o mesmo build serve na raiz de um domínio ou em /enxamecast/ no GitHub Pages.
  base: './',
  plugins: [react()],
})
