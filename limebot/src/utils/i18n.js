import { reactive } from 'vue'

const THEME_KEY = 'folo-theme'
const LOCALE_KEY = 'folo-locale'
const isBrowser = typeof window !== 'undefined'

const readStorage = (key, fallback) => {
  if (!isBrowser) return fallback
  return window.localStorage.getItem(key) || fallback
}

export const uiState = reactive({
  locale: readStorage(LOCALE_KEY, 'zh'),
  theme: readStorage(THEME_KEY, 'dark'),
})

const applyLocale = (locale) => {
  if (!isBrowser) return
  document.documentElement.lang = locale === 'zh' ? 'zh-CN' : 'en'
}

const applyTheme = (theme) => {
  if (!isBrowser) return
  document.documentElement.dataset.theme = theme
  document.documentElement.style.colorScheme = theme
}

applyLocale(uiState.locale)
applyTheme(uiState.theme)

export const setLocale = (locale) => {
  uiState.locale = locale
  if (isBrowser) {
    window.localStorage.setItem(LOCALE_KEY, locale)
  }
  applyLocale(locale)
}

export const toggleLocale = () => {
  setLocale(uiState.locale === 'zh' ? 'en' : 'zh')
}

export const setTheme = (theme) => {
  uiState.theme = theme
  if (isBrowser) {
    window.localStorage.setItem(THEME_KEY, theme)
  }
  applyTheme(theme)
}

export const toggleTheme = () => {
  setTheme(uiState.theme === 'dark' ? 'light' : 'dark')
}

export const t = (obj) => {
  if (!obj) return ''
  if (typeof obj === 'string') return obj
  return obj[uiState.locale] || obj.zh || obj.en || ''
}
