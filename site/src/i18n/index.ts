import { createContext, useContext } from 'react'
import { en, type Dict } from './en'
import { es } from './es'
import { ptBR } from './pt-BR'

export type Lang = 'en' | 'pt-BR' | 'es'

/** Para acrescentar um idioma: crie o arquivo com tipo `Dict` e registre aqui. */
export const LANGS: Record<Lang, { name: string; dict: Dict; terms: string }> = {
  en: { name: 'English', dict: en, terms: 'TERMS.md' },
  'pt-BR': { name: 'Português', dict: ptBR, terms: 'TERMOS.md' },
  es: { name: 'Español', dict: es, terms: 'TERMINOS.md' },
}

const STORAGE_KEY = 'enxamecast.site.lang'

/** "pt-PT" → "pt-BR", "es-MX" → "es"; `undefined` se não houver tradução. */
function match(code: string | null): Lang | undefined {
  const base = code?.toLowerCase().split('-')[0]
  return (Object.keys(LANGS) as Lang[]).find((l) => l.toLowerCase().split('-')[0] === base)
}

/** Ordem: `?lang=` do endereço, escolha salva, idiomas do navegador, inglês. */
export function initialLang(): Lang {
  const fromUrl = match(new URLSearchParams(location.search).get('lang'))
  if (fromUrl) return fromUrl
  try {
    const saved = match(localStorage.getItem(STORAGE_KEY))
    if (saved) return saved
  } catch {
    // Armazenamento bloqueado: segue com o idioma do navegador.
  }
  for (const code of navigator.languages) {
    const found = match(code)
    if (found) return found
  }
  return 'en'
}

export function saveLang(lang: Lang) {
  try {
    localStorage.setItem(STORAGE_KEY, lang)
  } catch {
    // Sem armazenamento, a escolha vale só para esta visita.
  }
  // Um `?lang=` antigo no endereço venceria a escolha nova ao recarregar.
  const url = new URL(location.href)
  if (url.searchParams.has('lang')) {
    url.searchParams.set('lang', lang)
    history.replaceState(null, '', url)
  }
}

export const LangContext = createContext<Lang>('en')
export const useLang = () => useContext(LangContext)
export const useT = () => LANGS[useContext(LangContext)].dict
