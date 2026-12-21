import { afterEach, expect, test, vi } from 'vitest'

import { ApiError } from './api'
import { errorText, languageOf, rolesText, setLanguage } from './text'

vi.stubGlobal('document', { documentElement: { lang: '' } })
vi.stubGlobal('localStorage', { setItem: vi.fn() })
afterEach(() => {
  setLanguage('nb')
})

test('the first language there is of those wanted', () => {
  expect(languageOf(['de', 'en-GB', 'nb'])).toBe('en')
  expect(languageOf(['', 'nn-NO'])).toBe('nb')
  expect(languageOf(['de'])).toBe('nb')
})

test('roles are told as a line', () => {
  const roles = (treasurer: boolean, administrator: boolean) =>
    rolesText({ treasurer, administrator })
  expect(roles(false, false)).toBe('Kan se')
  expect(roles(true, false)).toBe('Kasserer')
  expect(roles(true, true)).toBe('Kasserer og administrator')
  setLanguage('en')
  expect(roles(true, true)).toBe('Treasurer and administrator')
  expect(roles(false, true)).toBe('Administrator')
})

test('a refusal is told in words, whatever its code', () => {
  expect(errorText(new ApiError(409, 'last_administrator'))).toMatch(/minst én administrator/)
  expect(errorText(new ApiError(500, 'toString'))).toBe('Noe gikk galt. Prøv igjen.')
})
