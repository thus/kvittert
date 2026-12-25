// The server's API (server/src/api): requests to it, and what it answers.
import { signInUrl } from './session'

export type Language = 'en' | 'nb'

/** What one signs in with: `oidc` is the organization's own. */
export type Provider = 'oidc' | 'google' | 'microsoft' | 'github'

/** What a member may do besides seeing everything. */
export interface Roles {
  treasurer: boolean
  administrator: boolean
}

export type Organization = Roles & {
  id: string
  name: string
}

/** Someone with access, as administrators see them. */
export type Person = Roles & {
  id: string
  name: string
  email: string | null
  /** Whether the sign-in service vouched for `email`. */
  emailVerified: boolean
  provider: Provider
  /** Who the invitation they came by was for. */
  invitedAs: string | null
  /** Whether that was made on the server, rather than by an administrator. */
  byServer: boolean
  joinedAt: string
  lastSignIn: string
}

/** An invitation that is not used. */
export type Invitation = Roles & {
  id: string
  /** Who it is for. */
  name: string
  /** None if it was made on the server. */
  invitedBy: string | null
  expiresAt: string
  expired: boolean
}

export interface People {
  members: Person[]
  invitations: Invitation[]
  /** The latest change of the organization's name; `operator` if by who makes organizations. */
  renamed: { was: string; by: string; at: string; operator: boolean } | null
}

/** A new invitation, whose address is told only as it is made. */
export interface MadeInvitation {
  id: string
  url: string
  expiresAt: string
}

export interface MadeOrganization {
  id: string
  /** For its administrator, if that is someone else. */
  invitation: MadeInvitation | null
}

/** How much room its receipts take. */
export interface Used {
  receipts: number
  bytes: number
}

/** That of all in use, for those who may make them. */
export interface Storage {
  /** Of the whole database, in bytes. */
  database: number
  organizations: (Used & { id: string; name: string; madeAt: string })[]
}

/** One that waits for its first administrator, as those who may make them see it. */
export interface WaitingOrganization {
  id: string
  name: string
  invited: string | null
  expiresAt: string | null
  expired: boolean
}

/** What whoever has an invitation's link is told of it. */
export type Offer = Roles & {
  organization: string
  name: string
  /** None if it was made on the server. */
  invitedBy: string | null
  expiresAt: string
}

/** A refusal, with the server's code for it (server/src/error.rs). */
export class ApiError extends Error {
  readonly status: number
  readonly code: string

  constructor(status: number, code: string) {
    super(code)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }
}

/** With `body` as JSON, unless it is a file, which is sent as it is. */
async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const file = body instanceof Blob
  let response: Response
  let text: string
  try {
    response = await fetch(path, {
      method,
      // Which no other site can send (REQUEST_HEADER of the server).
      headers: {
        'x-kvittert-request': '1',
        'content-type': file ? 'application/octet-stream' : 'application/json',
      },
      ...(body === undefined ? {} : { body: file ? body : JSON.stringify(body) }),
    })
    text = await response.text()
  } catch {
    throw new ApiError(0, 'unreachable')
  }
  return answerOf(response, text) as T
}

/** What the server answered, or its refusal thrown. */
function answerOf(response: Response, text: string): unknown {
  let answer: unknown
  try {
    answer = text ? JSON.parse(text) : undefined
  } catch {
    // Not the server's own answer, but a proxy's before it.
    throw new ApiError(response.status, 'unreachable')
  }
  if (!response.ok) {
    const { code } = (answer ?? {}) as { code?: string }
    throw new ApiError(response.status, code ?? 'internal')
  }
  return answer
}

/** A file, whole. */
async function file(path: string, signal: AbortSignal): Promise<Blob> {
  let response: Response
  let content: Blob
  let refusal = ''
  try {
    response = await fetch(path, { signal })
    content = await response.blob()
    if (!response.ok) refusal = await content.text()
  } catch {
    throw new ApiError(0, 'unreachable')
  }
  if (!response.ok) answerOf(response, refusal)
  return content
}

export const api = {
  file,
  get: <T>(path: string) => request<T>('GET', path),
  post: <T = undefined>(path: string, body?: unknown) => request<T>('POST', path, body),
  put: <T = undefined>(path: string, body: unknown) => request<T>('PUT', path, body),
  delete: (path: string) => request<undefined>('DELETE', path),
}

/** Has who is no longer signed in do so, and come back. For pages, where nothing is lost by it. */
export function signInAgain(error: unknown): boolean {
  if (!(error instanceof ApiError) || error.status !== 401) return false
  window.location.assign(signInUrl(window.location.pathname + window.location.search))
  return true
}
