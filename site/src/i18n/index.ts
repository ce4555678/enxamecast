import { createContext, useContext } from 'react'
import { en, type Dict } from './en'
import { es } from './es'
import { ptBR } from './pt-BR'

export type Lang = 'en' | 'pt-BR' | 'es'

interface LangInfo {
  name: string
  short: string
  dict: Dict
  terms: string
  /** Pasta da página no site; o inglês fica na raiz. */
  path: string
  locale: string
}

/** Para acrescentar um idioma: crie o arquivo com tipo `Dict` e registre aqui. */
export const LANGS: Record<Lang, LangInfo> = {
  en: { name: 'English', short: 'EN', dict: en, terms: 'TERMS.md', path: '', locale: 'en_US' },
  'pt-BR': { name: 'Português', short: 'PT', dict: ptBR, terms: 'TERMOS.md', path: 'pt-br/', locale: 'pt_BR' },
  es: { name: 'Español', short: 'ES', dict: es, terms: 'TERMINOS.md', path: 'es/', locale: 'es_ES' },
}

export const STORAGE_KEY = 'enxamecast.site.lang'

/** O endereço decide o idioma: cada um tem a sua página. */
export function langFromPath(pathname = location.pathname): Lang {
  return (Object.keys(LANGS) as Lang[]).find((l) => LANGS[l].path && pathname.includes(`/${LANGS[l].path}`)) ?? 'en'
}

/** Raiz do site vista da página de um idioma. Relativa, para o build servir em qualquer pasta. */
export const rootFrom = (lang: Lang) => (import.meta.env.DEV ? '/' : LANGS[lang].path ? '../' : './')

/** Guarda a escolha, para a raiz do site não voltar ao idioma do navegador. */
export function saveLang(lang: Lang) {
  try {
    localStorage.setItem(STORAGE_KEY, lang)
  } catch {
    // Sem armazenamento, a escolha vale só para esta visita.
  }
}

export const LangContext = createContext<Lang>('en')
export const useLang = () => useContext(LangContext)
export const useT = () => LANGS[useContext(LangContext)].dict
