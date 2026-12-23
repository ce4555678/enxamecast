import { StrictMode } from 'react'
import { createRoot, hydrateRoot } from 'react-dom/client'
import '@fontsource/barlow/latin-400.css'
import '@fontsource/barlow/latin-500.css'
import '@fontsource/barlow/latin-600.css'
import './index.css'
import App from './App.tsx'
import { langFromPath } from './i18n'

const root = document.getElementById('root')!
const app = (
  <StrictMode>
    <App lang={langFromPath()} />
  </StrictMode>
)

// No build a página já vem escrita (scripts/prerender.mjs); no `npm run dev`, vem vazia.
if (root.firstElementChild) hydrateRoot(root, app)
else createRoot(root).render(app)
