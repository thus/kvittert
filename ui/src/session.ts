import { inject, type InjectionKey } from 'vue'

import { api, type Language, type Organization, type Provider } from './api'
import { setLanguage, t } from './text'

export interface Me {
  id: string
  name: string
  email: string | null
  language: Language
  provider: Provider
  /** Whether they may make organizations. */
  operator: boolean
  organizations: Organization[]
}

export const ME: InjectionKey<Me> = Symbol('me')

/** Who is signed in, whom main.ts provides. */
export function useMe(): Me {
  const me = inject(ME)
  if (!me) throw new Error('nobody is signed in')
  return me
}

/**
 * The organization whose accounts are shown: the only one there is for now. None for who has yet to
 * make it. A choice is to come with a second.
 */
export const useOrganization = (): Organization | undefined => useMe().organizations[0]

/** A provider one can sign in with, as the server lists them. */
export interface SignInOption {
  id: Provider
  /** Set for the organization's own, if it is named. */
  name: string | null
  /** Of the organization's own: its accounts, or usernames and passwords. */
  kind?: 'organization' | 'password'
}

/** As `id` is named within a sentence, as "organisasjonskonto", by its `option` if it is listed. */
export function providerName(id: Provider, option?: SignInOption): string {
  if (option?.name) return option.name
  return option?.kind === 'password' ? t.providers.password : t.providers[id]
}

/** As it is named alone, as "Organisasjonskonto". */
export function providerLabel(id: Provider, option?: SignInOption): string {
  const named = providerName(id, option)
  return named.charAt(0).toUpperCase() + named.slice(1)
}

/** With `switchAccount`, the provider asks which account to use. */
export const signInUrl = (returnTo: string, switchAccount = false) =>
  `/auth/login?return_to=${encodeURIComponent(returnTo)}${switchAccount ? '&switch=true' : ''}`

/** Where signing in with `provider` starts. */
export const signInWith = (provider: Provider, returnTo: string, switchAccount: boolean) =>
  `${signInUrl(returnTo, switchAccount)}&provider=${provider}`

const INVITE = '/invite/'
/** The token of the invitation that `path` is the page of. */
export const invitationOf = (path: string): string | undefined =>
  path.startsWith(INVITE) ? path.slice(INVITE.length) : undefined

/**
 * Where signing in with `provider` starts for who has the invitation of `token`. It asks which
 * account to use, as that is the one that gets access.
 */
export const acceptWith = (provider: Provider, token: string) =>
  `${signInWith(provider, INVITE + token, true)}&invitation=${encodeURIComponent(token)}`

export async function changeLanguage(language: Language): Promise<void> {
  await api.put('/api/me/language', { language })
  setLanguage(language)
}

export async function signOut(): Promise<void> {
  const { location } = await api.post<{ location: string }>('/auth/logout')
  window.location.assign(location)
}

export interface Notice {
  title: string
  text: string
  link: { text: string; href: string }
}

/** What the page where sign-ins and sign-outs end says, by its address. */
export function signedOutNotice(query: URLSearchParams): Notice {
  const reason = query.get('reason') ?? ''
  const returnTo = query.get('return_to') ?? '/'
  if (reason === 'invitation_gone') return invitationGone()
  const reasons: Partial<Record<string, string>> = t.signedOut.reasons
  const known = Object.hasOwn(reasons, reason)
  // Signing in again as before would be refused again.
  const denied = reason === 'no_access'
  return {
    title: denied ? t.signedOut.noAccess : known ? t.signedOut.failed : t.signedOut.title,
    text: known ? (reasons[reason] ?? '') : '',
    link: {
      text: denied ? t.signedOut.otherAccount : t.signedOut.signIn,
      // Who came by an invitation has to use it again, from its own page.
      href: invitationOf(returnTo) === undefined ? signInUrl(returnTo, denied) : returnTo,
    },
  }
}

/** For who has a link that is used, withdrawn or past its time, or never was one. */
export const invitationGone = (): Notice => ({
  title: t.invitation.gone,
  text: t.invitation.goneText,
  link: { text: t.signedOut.signIn, href: signInUrl('/') },
})
