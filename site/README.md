# Site do Enxamecast

Página de apresentação e downloads, em Vite + React + TypeScript. É independente do app: não entra no build do Tauri.

```
npm install
npm run dev      # desenvolvimento
npm run build    # confere os tipos e gera dist/
npm run lint
```

- **Idiomas:** `src/i18n/`. O inglês (`en.ts`) define os textos; se faltar um em outro idioma, o build falha. O site usa `?lang=`, depois a escolha salva, depois o idioma do navegador.
- **Downloads:** `src/downloads.ts`. A página consulta a última release no GitHub. `FALLBACK` guarda a versão usada quando o GitHub não responde. A release precisa ter `.exe`, `.msi`, `.deb`, `.rpm` e `.AppImage`.
- **Recomendações:** `ADVICE`, no mesmo arquivo, diz qual instalador indicar para cada sistema.
- **Favo:** `src/buffer.ts` simula o buffer de RAM do app; `src/components/Comb.tsx` desenha.
- **Telas:** `public/telas/`, capturas da interface real em cada idioma, com dados de exemplo.

O build usa caminhos relativos, então `dist/` funciona na raiz de um domínio ou numa subpasta (GitHub Pages).

## Publicação

O workflow `.github/workflows/site.yml` publica no GitHub Pages quando uma mudança em `site/` chega à `main`. Antes da primeira vez, escolha **GitHub Actions** em Settings > Pages > Source.
