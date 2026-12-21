// Has Ingrid of deploy/demo/dex.yaml make an organization, and invites the others, who join. Does
// nothing if there is one. Run by `docker compose run --rm demo`.
import forward from '../e2e/forward.ts'

const app = process.env.LEDGER_URL ?? 'http://ledger.localhost:8390'

const OPERATOR = 'ingrid.solberg'
const others = [
  { login: 'henrik.aasen', name: 'Henrik Aasen', treasurer: true, administrator: false },
  { login: 'marte.lunde', name: 'Marte Lunde', treasurer: false, administrator: true },
  { login: 'jonas.strand', name: 'Jonas (revisor)', treasurer: false, administrator: false },
]

/** Signs in as a browser would, by an invitation if there is one. Returns the application's cookies. */
async function signIn(login: string, invitation?: string): Promise<string> {
  const jars = new Map<string, Map<string, string>>()
  let url = new URL('/auth/login?return_to=%2Fapi%2Fme', app)
  if (invitation) url.searchParams.set('invitation', invitation)
  let body: URLSearchParams | undefined
  for (let step = 0; step < 12; step++) {
    const jar = jars.get(url.host) ?? new Map<string, string>()
    jars.set(url.host, jar)
    const cookie = [...jar].map(([name, value]) => `${name}=${value}`).join('; ')
    const response: Response = await fetch(url, {
      redirect: 'manual',
      headers: { cookie },
      ...(body ? { method: 'POST', body } : {}),
    })
    body = undefined
    for (const line of response.headers.getSetCookie()) {
      const [, name, value] = /^([^=]+)=([^;]*)/.exec(line) ?? []
      if (name) jar.set(name, value ?? '')
    }
    const location = response.headers.get('location')
    if (location) url = new URL(location, url)
    else if (url.origin === new URL(app).origin) {
      if (!response.ok || url.pathname === '/signed-out') {
        throw new Error(`${login}: ${url.pathname}${url.search}: ${String(response.status)}`)
      }
      return [...jar].map(([name, value]) => `${name}=${value}`).join('; ')
    } else body = new URLSearchParams({ login: `${login}@fau.example`, password: 'password' })
  }
  throw new Error(`${login}: cannot sign in`)
}

const stop = await forward()
try {
  const cookie = await signIn(OPERATOR)
  const call = async (method: string, path: string, body?: unknown): Promise<unknown> => {
    const response = await fetch(new URL(path, app), {
      method,
      headers: { cookie, 'x-ledger-request': '1', 'content-type': 'application/json' },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    })
    const text = await response.text()
    if (!response.ok) throw new Error(`${method} ${path}: ${String(response.status)} ${text}`)
    return text ? (JSON.parse(text) as unknown) : undefined
  }
  const me = (await call('GET', '/api/me')) as { organizations: unknown[] }
  if (me.organizations.length > 0) {
    console.log('There is an organization already.')
  } else {
    const organization = { name: 'FAU Solbakken skole' }
    const { id } = (await call('POST', '/api/organizations', organization)) as { id: string }
    for (const { login, ...invitation } of others) {
      const path = `/api/organizations/${id}/invitations`
      const { url } = (await call('POST', path, invitation)) as { url: string }
      await signIn(login, url.split('/').at(-1))
    }
    console.log(`Made ${organization.name} at ${app}`)
  }
} finally {
  stop()
}
