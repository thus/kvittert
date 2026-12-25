// Has Ingrid of deploy/demo/dex.yaml make an organization, and invites the others, who join. Does
// nothing if there is one. Run by `docker compose run --rm demo`.
import forward from '../e2e/forward.ts'

const app = process.env.KVITTERT_URL ?? 'http://kvittert.localhost:8390'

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

/** A page with `lines` of text, as a receipt is. */
function pdf(lines: string[]): string {
  const text = lines.map((line) => `(${line.replace(/[()\\]/g, '')}) Tj T*`).join(' ')
  const content = `BT /F1 14 Tf 20 TL 40 240 Td ${text} ET`
  const objects = [
    '<< /Type /Catalog /Pages 2 0 R >>',
    '<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
    '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 280 280] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>',
    `<< /Length ${String(content.length)} >>\nstream\n${content}\nendstream`,
    '<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>',
  ]
  let file = '%PDF-1.4\n'
  const at = objects.map((object, index) => {
    const start = file.length
    file += `${String(index + 1)} 0 obj\n${object}\nendobj\n`
    return `${String(start).padStart(10, '0')} 00000 n \n`
  })
  const table = `xref\n0 6\n0000000000 65535 f \n${at.join('')}`
  return `${file}${table}trailer << /Size 6 /Root 1 0 R >>\nstartxref\n${String(file.length)}\n%%EOF\n`
}

/** What the treasurer, by `cookie`, has recorded since the accounts began. */
async function keepBooks(organization: string, cookie: string): Promise<void> {
  const path = `/api/organizations/${organization}`
  const post = async (route: string, body: unknown): Promise<string> => {
    const file = typeof body === 'string'
    const response = await fetch(new URL(`${path}/${route}`, app), {
      method: 'POST',
      headers: {
        cookie,
        'x-kvittert-request': '1',
        'content-type': file ? 'application/pdf' : 'application/json',
      },
      body: file ? body : JSON.stringify(body),
    })
    const text = await response.text()
    if (!response.ok) throw new Error(`${route}: ${String(response.status)} ${text}`)
    return (JSON.parse(text) as { id: string }).id
  }
  const account = (
    number: number,
    kind: string,
    name: string,
    opening: number,
    bankNumber: string | null = null,
  ) => post('accounts', { number, kind, name, opening, bankNumber })
  const category = (number: number, kind: string, name: string) =>
    post('categories', { number, kind, name })
  const activity = (name: string, day: string | null) => post('activities', { name, day })
  const bank = await account(1920, 'bank', 'Brukskonto', 1_845_250, '12345678903')
  await account(1930, 'savings', 'Sparekonto', 2_500_000, '12345678911')
  const vipps = await account(1970, 'vipps', 'Vipps', 0)
  const kiosk = await category(3010, 'income', 'Kiosk')
  const raffle = await category(3020, 'income', 'Loddsalg')
  const grants = await category(3400, 'income', 'Tilskudd')
  const food = await category(4010, 'expense', 'Mat og drikke')
  const prizes = await category(4020, 'expense', 'Premier')
  const equipment = await category(6500, 'expense', 'Utstyr')
  const fees = await category(7770, 'expense', 'Gebyrer')
  const club = await activity('Fredagsklubb', null)
  const autumn = await activity('Høstfest', '2026-10-16')
  const christmas = await activity('Juleverksted', '2026-12-03')
  await activity('Sommeravslutning', '2027-06-11')

  type Part = [category: string, activity: string | null, amount: number]
  const record = async (
    kind: 'income' | 'expense' | 'outlay' | 'transfer',
    day: string,
    description: string,
    party: string | null,
    account: string,
    parts: Part[],
    more: { noReceipt?: string; corrects?: string; to?: string; amount?: number } = {},
  ) => {
    const total = parts.reduce((sum, [, , amount]) => sum + amount, 0)
    const receipts: string[] = []
    if ((kind === 'expense' || kind === 'outlay') && !more.noReceipt) {
      const name = encodeURIComponent(`${description}.pdf`)
      const page = pdf(['KVITTERING', day, '', `Sum ${(total / 100).toFixed(2)} kr`])
      receipts.push(await post(`receipts?name=${name}`, page))
    }
    return post('entries', {
      id: crypto.randomUUID(),
      kind,
      day,
      description,
      party,
      account,
      lines: parts.map(([category, activity, amount]) => ({ category, activity, amount })),
      receipts,
      ...more,
    })
  }
  const pay = (day: string, ...outlays: string[]) =>
    post('payments', { id: crypto.randomUUID(), day, account: bank, outlays })

  await record('income', '2026-09-02', 'Driftstilskudd', 'Kommunen', bank, [
    [grants, null, 1_200_000],
  ])
  const pizza = await record('outlay', '2026-09-11', 'Pizza', 'Jonas Strand', bank, [
    [food, club, 96_000],
  ])
  await pay('2026-09-14', pizza)
  const sausages = await record(
    'outlay',
    '2026-10-14',
    'Pølser, brød og saft',
    'Marte Lunde',
    bank,
    [[food, autumn, 184_350]],
  )
  await pay('2026-10-19', sausages)
  await record('expense', '2026-10-15', 'Premier og pynt', 'Nille', bank, [
    [prizes, autumn, 89_900],
    [equipment, autumn, 24_950],
  ])
  await record('income', '2026-10-16', 'Kiosk på høstfesten', null, vipps, [
    [kiosk, autumn, 642_000],
    [raffle, autumn, 318_000],
  ])
  await record('transfer', '2026-10-20', 'Oppgjør fra Vipps', null, vipps, [[fees, null, 16_800]], {
    to: bank,
    amount: 943_200,
  })
  await record('income', '2026-11-13', 'Kiosk', null, vipps, [[kiosk, club, 118_000]])
  const wrong = await record('outlay', '2026-12-01', 'Lim og papir', 'Marte Lunde', bank, [
    [equipment, christmas, 45_600],
  ])
  await record(
    'outlay',
    '2026-12-01',
    'Lim og papir',
    'Marte Lunde',
    bank,
    [[equipment, christmas, 54_600]],
    { corrects: wrong },
  )
  await record(
    'outlay',
    '2026-12-03',
    'Pepperkaker',
    'Ingrid Solberg',
    bank,
    [[food, christmas, 32_000]],
    { noReceipt: 'Kvitteringen er borte' },
  )
  await record('outlay', '2026-12-11', 'Brus og snacks', 'Jonas Strand', bank, [
    [food, club, 41_250],
  ])

  // As by a file: most of it is recorded above, and some is to be.
  const line = (day: string, description: string, amount: number) => ({ day, description, amount })
  await post('bank', {
    file: 'Brukskonto desember.csv',
    accounts: [
      {
        account: bank,
        lines: [
          line('2026-12-07', 'Overføring Marte Lunde FAU-12', -54_600),
          line('2026-12-08', 'Overføring Ingrid Solberg', -32_000),
          line('2026-12-14', 'Vipps utbetaling', 115_935),
          line('2026-12-15', 'Rema 1000 Solbakken', -27_490),
          line('2026-12-18', 'Gebyr nettbank', -7_500),
        ],
      },
    ],
  })
}

const stop = await forward()
try {
  const cookie = await signIn(OPERATOR)
  const call = async (method: string, path: string, body?: unknown): Promise<unknown> => {
    const response = await fetch(new URL(path, app), {
      method,
      headers: { cookie, 'x-kvittert-request': '1', 'content-type': 'application/json' },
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
    await keepBooks(id, await signIn('henrik.aasen'))
    console.log(`Made ${organization.name} at ${app}`)
  }
} finally {
  stop()
}
