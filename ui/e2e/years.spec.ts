import { expect, test, type Page } from '@playwright/test'

import { banner, expectSound, fillSignIn } from './pages.ts'

// Of an organization of Tone's own, whose accounts began a year before the others'.
test.use({ storageState: { cookies: [], origins: [] } })

const headers = { 'x-kvittert-request': '1' }

/** Sends `data`, and gives what it made. */
async function send(page: Page, method: 'POST' | 'PUT', path: string, data: object) {
  const answer = await page.request.fetch(path, { method, data, headers })
  expect(answer.ok(), await answer.text()).toBe(true)
  return answer.status() === 204 ? '' : ((await answer.json()) as { id: string }).id
}

/** An organization with a year that is over, and with what stops it from being closed. */
async function withYear(page: Page) {
  const name = `FAU Åsen ${Date.now().toString(36)}`
  const id = await send(page, 'POST', '/api/organizations', { name })
  const path = `/api/organizations/${id}`
  const people = (await (await page.request.get(`${path}/people`)).json()) as {
    members: { id: string }[]
  }
  const roles = { treasurer: true, administrator: true }
  await page.request.put(`${path}/members/${people.members[0]?.id ?? ''}`, { data: roles, headers })
  await page.request.put(`${path}/settings`, {
    data: { prefix: 'FAU', begins: '2025-08-01' },
    headers,
  })
  const account = (number: number, kind: string, name: string, opening: number) =>
    send(page, 'POST', `${path}/accounts`, { number, kind, name, opening })
  const bank = await account(1920, 'bank', 'Drift', 100_000)
  await account(1970, 'vipps', 'Vipps', 30_000)
  const food = { number: 4010, kind: 'expense', name: 'Mat' }
  const category = await send(page, 'POST', `${path}/categories`, food)
  const record = (kind: string, day: string, description: string, amount: number) => {
    const lines = [{ category, activity: null, amount }]
    return send(page, 'POST', `${path}/entries`, {
      ...{ id: crypto.randomUUID(), kind, day, description, party: 'Liv', noReceipt: 'Mistet' },
      ...{ account: bank, lines, receipts: [] },
    })
  }
  const buns = await record('expense', '2026-06-17', 'Boller', 25_000)
  await record('outlay', '2026-07-30', 'Ballonger', 4_000)
  const lines = [
    { day: '2026-06-17', description: 'Kiwi', amount: -25_000 },
    { day: '2026-07-31', description: 'Gebyr', amount: -1_500 },
  ]
  const balance = { day: '2026-07-31', amount: 73_500 }
  await page.request.post(`${path}/bank`, {
    data: { file: 'dnb.csv', accounts: [{ account: bank, balance, lines }] },
    headers,
  })
  return { id, buns }
}

test('closes a year once it is in order, and opens it again', async ({ page }) => {
  await page.goto('/ledgers')
  await fillSignIn(page, 'tone')
  await expect(banner(page).getByText('Tone Two')).toBeVisible()
  const { id, buns } = await withYear(page)
  const main = page.getByRole('main')
  const reports = `/${id}/reports?year=2025`

  // Not the one that goes on.
  await page.goto(`/${id}/reports`)
  await expect(page.getByRole('heading', { level: 1, name: /^Regnskap 20/ })).toBeVisible()
  await expect(main.getByRole('button', { name: 'Avslutt året' })).toHaveCount(0)

  await page.goto(reports)
  await expect(page.getByRole('heading', { name: 'Regnskap 2025/26' })).toBeVisible()
  await expectSound(page)
  await main.getByRole('button', { name: 'Avslutt året' }).click()
  const dialog = page.getByRole('dialog', { name: 'Avslutt 2025/26' })
  const row = (text: string | RegExp) => dialog.getByRole('listitem').filter({ hasText: text })
  await expect(row('2 transaksjoner fra banken er ikke ført')).toContainText('Må ordnes')
  await expect(row('1920 Drift stemmer ikke')).toContainText('Må ordnes')
  await expect(row('1920 Drift stemmer ikke')).toContainText('250,00')
  await expect(row('1920 Drift stemmer ikke').getByRole('link', { name: 'FAU-1' })).toBeVisible()
  await expect(row('1970 Vipps hadde penger')).toContainText('300,00')
  await expect(row('1 utlegg var ikke betalt')).toBeVisible()
  await expect(row('2 kjøp har forklaring')).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Avslutt året' })).toBeDisabled()
  await expectSound(page)

  // Each leads to where it is put in order.
  await dialog.getByRole('link', { name: '2 transaksjoner fra banken' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Bank' })).toBeVisible()
  const bank = (await (await page.request.get(`/api/organizations/${id}/bank`)).json()) as {
    lines: { id: string; description: string }[]
  }
  const line = (what: string) => bank.lines.find((each) => each.description === what)?.id ?? ''
  const change = (what: string, data: object) =>
    send(page, 'PUT', `/api/organizations/${id}/bank/${line(what)}`, data)
  await change('Kiwi', { entry: buns, skipped: false })
  await page.goto(`/${id}/entries/new?line=${line('Gebyr')}`)
  await page.getByLabel('Kategori').selectOption({ index: 1 })
  await page.getByLabel('Har ikke kvittering').check()
  await page.getByLabel('Hvorfor mangler kvitteringen?').fill('Gebyr til banken')
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Bank' })).toBeVisible()

  await page.goto(reports)
  await main.getByRole('button', { name: 'Avslutt året' }).click()
  await expect(row('2 kjøp har forklaring')).toHaveCount(0)
  await expect(dialog.getByText('Må ordnes')).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Avslutt året' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(page.getByRole('status').filter({ hasText: 'er avsluttet' })).toHaveText(
    '2025/26 er avsluttet.',
  )
  await expect(main).toBeFocused()
  await expect(main.getByText(/^Avsluttet .* av Tone Two$/)).toBeVisible()
  await expect(main.getByRole('button', { name: 'Avslutt året' })).toHaveCount(0)
  await expectSound(page)

  // What the bank tells of it later is recorded in the next, once one confirms it.
  const { lines, accounts } = {
    lines: [{ day: '2026-07-30', description: 'Til Liv', amount: -4_000 }],
    accounts: (
      (await (await page.request.get(`/api/organizations/${id}/books`)).json()) as {
        accounts: { id: string }[]
      }
    ).accounts,
  }
  const late = { file: 'dnb.csv', accounts: [{ account: accounts[0]?.id, lines }] }
  await page.request.post(`/api/organizations/${id}/bank`, { data: late, headers })
  await page.goto(`/${id}/bank`)
  await expect(main.getByText(/Føres 1\. aug\. 2026, fordi året før er avsluttet/)).toBeVisible()
  await expectSound(page)
  await main.getByRole('button', { name: /^Stemmer/ }).click()
  await expect(
    page.getByRole('status').filter({ hasText: 'Utbetalingen av FAU-2 er ført.' }),
  ).toBeVisible()

  // What is in it stays, and so does what it began with.
  await page.goto(`/${id}/entries/${buns}`)
  await expect(main.getByText('2025/26 er avsluttet, så bilaget kan ikke rettes')).toBeVisible()
  await expect(main.getByRole('link', { name: 'Rett' })).toHaveCount(0)
  await expect(main.getByRole('button', { name: 'Null ut bilaget' })).toHaveCount(0)
  await expectSound(page)
  await page.goto(`/${id}/entries/${buns}/correct`)
  await expect(page.getByRole('heading', { name: 'Finnes ikke' })).toBeVisible()
  await page.goto(`/${id}/entries/new`)
  await page.getByLabel('Dato').fill('2026-07-31')
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByLabel('Dato')).toHaveAccessibleDescription(
    /Datoen må være fra 1\. aug\. 2026 til i dag/,
  )
  await page.goto(`/${id}/settings`)
  await page.getByRole('button', { name: /Drift/ }).click()
  await expect(page.getByLabel('Saldo ved starten')).not.toBeEditable()
  await expectSound(page)

  await page.goto(reports)
  await main.getByRole('button', { name: 'Åpne året igjen' }).click()
  const opening = page.getByRole('dialog', { name: 'Åpne 2025/26 igjen' })
  await opening.getByRole('button', { name: 'Åpne året igjen' }).click()
  await expect(opening.getByLabel('Hvorfor?')).toBeFocused()
  await expect(opening.getByLabel('Hvorfor?')).toHaveAccessibleDescription('Skriv hvorfor.')
  await expectSound(page)
  await opening.getByLabel('Hvorfor?').fill('Glemt faktura')
  await opening.getByRole('button', { name: 'Åpne året igjen' }).click()
  await expect(opening).toHaveCount(0)
  await expect(main.getByRole('button', { name: 'Avslutt året' })).toBeVisible()
  await page.goto(`/${id}/entries/${buns}`)
  await expect(main.getByRole('link', { name: 'Rett' })).toBeVisible()
})
