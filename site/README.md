# Site do Enxamecast

Página de apresentação e downloads, em Vite + React + TypeScript. É independente do app: não entra no build do Tauri.

```
npm install
npm run dev      # desenvolvimento
npm run build    # confere os tipos e gera dist/
npm run lint
```

- **Idiomas:** `src/i18n/`. O inglês (`en.ts`) define os textos; se faltar um em outro idioma, o build falha. Cada idioma tem a sua página: `/` (inglês), `/pt-br/` e `/es/`. A raiz leva a pessoa para o idioma da escolha salva ou do navegador.
- **SEO:** `src/entry-server.tsx` define título, descrição, canonical, hreflang, Open Graph e dados estruturados. Depois do build, `scripts/prerender.mjs` grava o HTML pronto de cada idioma e o `sitemap.xml`. Se o endereço do site mudar, troque `SITE`.
- **Imagens de compartilhamento:** `public/og/`, 1200 × 630, uma por idioma.
- **Downloads:** `src/downloads.ts`. A página consulta a última release no GitHub. `FALLBACK` guarda a versão usada quando o GitHub não responde. A release precisa ter `.exe`, `.msi`, `.deb`, `.rpm` e `.AppImage`.
- **Recomendações:** `ADVICE`, no mesmo arquivo, diz qual instalador indicar para cada sistema.
- **Favo:** `src/buffer.ts` simula o buffer de RAM do app; `src/components/Comb.tsx` desenha.
- **Logo:** `public/favicon.svg` é cópia de `assets/icon.svg`. É laranja, então use sobre fundo escuro, nunca sobre o mel.
- **Telas:** `public/telas/`, capturas da interface real em cada idioma, com dados de exemplo.

O build usa caminhos relativos, então `dist/` funciona na raiz de um domínio ou numa subpasta (GitHub Pages).

## Publicação

O workflow `.github/workflows/site.yml` publica no GitHub Pages quando uma mudança em `site/` chega à `main`. Antes da primeira vez, escolha **GitHub Actions** em Settings > Pages > Source.
