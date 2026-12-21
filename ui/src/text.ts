// The UI's text and how dates are written, in the language chosen: every text is in src/text, in one
// file for each language.
import { ref, shallowReactive } from 'vue'

import { ApiError, type Language, type Roles } from './api'
import { recall, remember } from './storage'
import { en } from './text/en'
import { nb, type Text } from './text/nb'

const texts: Record<Language, Text> = { en, nb }

/** Each language's name, in that language. */
export const languageNames: Record<Language, string> = { en: 'English', nb: 'Norsk' }

export const language = ref<Language>('nb')

/** Read it where it is shown, or in a computed: it changes with the language. */
export const t: Text = shallowReactive({ ...nb })

const storageKey = 'language'

/** Shows everything in `chosen`, also the next time, until we know who it is. */
export function setLanguage(chosen: Language): void {
  language.value = chosen
  Object.assign(t, texts[chosen])
  document.documentElement.lang = chosen
  remember(storageKey, chosen)
}

/** The one of the first of `tags`, such as `nb-NO`, that there is. */
export function languageOf(tags: readonly string[]): Language {
  for (const tag of tags) {
    const language = tag.toLowerCase().split('-')[0] ?? ''
    if (language === 'en') return 'en'
    if (['nb', 'no', 'nn'].includes(language)) return 'nb'
  }
  return 'nb'
}

/** The language chosen here last, or the browser's. */
export function restoreLanguage(): void {
  setLanguage(languageOf([recall(storageKey) ?? '', ...navigator.languages]))
}

/** The day of a moment, such as "14. des. 2026", where one is. */
export const formatMoment = (iso: string): string =>
  new Intl.DateTimeFormat(t.locale, { dateStyle: 'medium' }).format(new Date(iso))

/** A day, such as "9. okt. 2026", of `2026-10-09`. */
export const formatDay = (day: string): string =>
  new Intl.DateTimeFormat(t.locale, { dateStyle: 'medium', timeZone: 'UTC' }).format(new Date(day))

/** As "Kasserer og administrator", or "Kan se" for who has no role. */
export function rolesText({ treasurer, administrator }: Roles): string {
  const names = [treasurer && t.roles.treasurer, administrator && t.roles.administrator]
  const [first, ...rest] = names.filter((name) => name !== false)
  if (first === undefined) return t.roles.viewer
  return new Intl.ListFormat(t.locale).format([first, ...rest.map((name) => name.toLowerCase())])
}

/** What to tell of something that went wrong. */
export function errorText(error: unknown): string {
  const texts: Partial<Record<string, string>> = t.errors
  const code = error instanceof ApiError ? error.code : ''
  if (!(error instanceof ApiError)) console.error(error)
  return (Object.hasOwn(texts, code) ? texts[code] : undefined) ?? t.errors.other
}
