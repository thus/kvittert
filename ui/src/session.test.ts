import { expect, test } from 'vitest'

import {
  acceptWith,
  invitationOf,
  placeOf,
  providerLabel,
  providerName,
  signedOutNotice,
  signInWith,
} from './session'

const notice = (query: string) => signedOutNotice(new URLSearchParams(query))

test('signing in again leads back to where one was', () => {
  expect(notice('reason=expired&return_to=%2Fpeople%3Fa%3D1').link.href).toBe(
    '/auth/login?return_to=%2Fpeople%3Fa%3D1',
  )
  expect(notice('').title).toBe('Du er logget ut')
  expect(notice('').text).toBe('')
})

test('who has no access is offered another account', () => {
  const { title, link } = notice('reason=no_access')
  expect(title).toBe('Ingen tilgang')
  expect(link.href).toContain('switch=true')
})

test('an unknown reason is not repeated', () => {
  expect(notice('reason=toString').text).toBe('')
  expect(notice('reason=<b>').title).toBe('Du er logget ut')
})

test('who failed to accept an invitation is led back to it', () => {
  const { title, link } = notice('reason=refused&return_to=%2Finvite%2Fabc')
  expect(title).toBe('Innloggingen mislyktes')
  expect(link.href).toBe('/invite/abc')
  // But not to one that is of no more use.
  const gone = notice('reason=invitation_gone&return_to=%2Finvite%2Fabc')
  expect(gone.title).toBe('Invitasjonen gjelder ikke lenger')
  expect(gone.link.href).toBe('/auth/login?return_to=%2F')
})

test('an invitation is accepted by signing in with an account one chooses', () => {
  expect(invitationOf('/invite/a-b_c')).toBe('a-b_c')
  expect(invitationOf('/people')).toBeUndefined()
  expect(acceptWith('google', 'a-b_c')).toBe(
    '/auth/login?return_to=%2Finvite%2Fa-b_c&switch=true&provider=google&invitation=a-b_c',
  )
})

test('signing in with a provider keeps where one was going', () => {
  expect(signInWith('github', '/people', true)).toBe(
    '/auth/login?return_to=%2Fpeople&switch=true&provider=github',
  )
  expect(providerName('oidc')).toBe('organisasjonskonto')
  const password = { id: 'oidc', name: null, kind: 'password' } as const
  expect(providerLabel('oidc', password)).toBe('Brukernavn og passord')
  expect(providerName('oidc', { ...password, name: 'Gjester' })).toBe('Gjester')
})

test('an address is of the organization it begins with', () => {
  const of = (digit: string) => ({
    id: `${digit.repeat(8)}-0000-4000-8000-000000000000`,
    name: digit,
    treasurer: false,
    administrator: false,
  })
  const [a, b] = [of('a'), of('b')]
  expect(placeOf(`/${b.id}/entries`, [a, b])).toEqual({ organization: b })
  expect(placeOf(`/${b.id}`, [b])).toEqual({ organization: b })
  // Not of the only one, if it is of another.
  expect(placeOf(`/${b.id}/entries`, [a])).toEqual({})
  // One that is of none is of the only one, but never of one of several.
  expect(placeOf('/entries/new', [a])).toEqual({
    organization: a,
    instead: `/${a.id}/entries/new`,
  })
  expect(placeOf('/', [a])).toEqual({ organization: a, instead: `/${a.id}/` })
  for (const path of ['/', '/entries']) expect(placeOf(path, [a, b])).toEqual({})
  for (const path of ['/ledgers', '/ledgers/']) expect(placeOf(path, [a])).toEqual({})
  expect(placeOf('/', [])).toEqual({})
})
