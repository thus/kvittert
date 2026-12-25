import { expect, test, type Page } from '@playwright/test'

import { banner, expectSound, fillSignIn } from './pages.ts'

// Of an organization of Tone's own, whose accounts began a year before the others'.
test.use({ storageState: { cookies: [], origins: [] } })

const headers = { 'x-kvittert-request': '1' }

/** Sends `data`, and gives the ID of what it made. */
async function send(page: Page, method: 'POST' | 'PUT', path: string, data: object) {
  const answer = await page.request.fetch(path, { method, data, headers })
  expect(answer.ok(), await answer.text()).toBe(true)
  return answer.status() === 204 ? '' : ((await answer.json()) as { id: string }).id
}

/** An organization with something bought for a party in each of two years. */
async function withTwoYears(page: Page) {
  const name = `FAU Furua ${Date.now().toString(36)}`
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
  const make = (what: string, data: object) => send(page, 'POST', `${path}/${what}`, data)
  const bank = await make('accounts', { number: 1920, kind: 'bank', name: 'Drift', opening: 0 })
  const food = await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  await make('categories', { number: 3010, kind: 'income', name: 'Kiosk' })
  const party = await make('activities', { name: 'Sommerfest', day: null })
  for (const [day, amount] of [
    ['2026-06-17', 800_000],
    ['2026-10-01', 90_000],
  ] as const) {
    await make('entries', {
      ...{ id: crypto.randomUUID(), kind: 'expense', day, description: 'Pølser', party: 'Liv' },
      ...{ noReceipt: 'Mistet', account: bank, receipts: [] },
      lines: [{ category: food, activity: party, amount }],
    })
  }
  return { id, party }
}

test('plans a year if one wants to, and compares it with what came', async ({ page }) => {
  await page.goto('/ledgers')
  await fillSignIn(page, 'tone')
  await expect(banner(page).getByText('Tone Two')).toBeVisible()
  const { id, party } = await withTwoYears(page)
  const main = page.getByRole('main')

  // Without one, nothing is told of it but how to make it.
  await page.goto(`/${id}/reports?year=2026`)
  await expect(page.getByRole('columnheader', { name: '2026/27' })).toBeVisible()
  await expect(page.getByRole('columnheader', { name: 'Budsjett' })).toHaveCount(0)
  await main.getByRole('link', { name: 'Budsjett' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Budsjett 2026/27' })).toBeVisible()
  await expect(main).toBeFocused()
  await expect(main.getByText('Dere trenger det ikke for å føre regnskap.')).toBeVisible()
  await expectSound(page)
  await main.getByRole('link', { name: 'Lag budsjett' }).click()
  await expect(main.getByRole('button', { name: 'Hent fra budsjettet' })).toHaveCount(0)
  await expectSound(page)

  // By what last year came to, and one more, first with something wrong.
  await main.getByRole('button', { name: 'Hent fra regnskapet for 2025/26' }).click()
  const group = (name: string) => main.getByRole('group', { name, exact: true })
  const party1 = group('Sommerfest')
  await expect(party1.getByLabel('Beløp')).toHaveValue('8000,00')
  await expect(party1.getByLabel('Beløp')).toHaveAccessibleDescription(
    /^I 2025\/26 ble det 8\s000,00/,
  )
  await party1.getByLabel('Beløp').fill('5000')
  await party1.getByRole('button', { name: 'Legg til kategori' }).click()
  await expect(party1.getByLabel('Kategori').nth(1)).toBeFocused()
  await party1.getByLabel('Kategori').nth(1).selectOption({ label: '4010 Mat' })
  await party1.getByLabel('Beløp').nth(1).fill('12 000')
  await main.getByRole('button', { name: 'Lagre' }).click()
  await expect(party1.getByLabel('Kategori').nth(1)).toBeFocused()
  await expect(party1.getByLabel('Kategori').nth(1)).toHaveAccessibleDescription(/to ganger/)
  await expectSound(page)
  await party1.getByLabel('Kategori').nth(1).selectOption({ label: '3010 Kiosk' })
  await group('Uten aktivitet').getByRole('button', { name: 'Legg til kategori' }).click()
  await group('Uten aktivitet').getByLabel('Kategori').selectOption({ label: '4010 Mat' })
  await group('Uten aktivitet').getByLabel('Beløp').fill('500')
  await expect(main.getByText(/^6\s500,00 kr$/)).toBeVisible()

  await group('Uten aktivitet').getByLabel('Beløp').fill('450')
  // What is written while it is being saved is not lost, nor taken for someone else's change.
  let go = () => {}
  const held = new Promise<void>((resolve) => {
    go = resolve
  })
  await page.route('**/budget', async (route) => {
    await held
    await route.continue()
  })
  await main.getByRole('button', { name: 'Lagre' }).click()
  await group('Uten aktivitet').getByLabel('Beløp').fill('500')
  go()
  await page.getByRole('dialog').getByRole('button', { name: 'Fortsett' }).click()
  await page.unroute('**/budget')

  // Not lost by going elsewhere.
  await banner(page).getByRole('link', { name: 'Bilag', exact: true }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Fortsett' }).click()
  await main.getByRole('button', { name: 'Lagre' }).click()

  await expect(page.getByRole('heading', { level: 1, name: 'Budsjett 2026/27' })).toBeVisible()
  const row = (name: string | RegExp) => page.getByRole('row', { name }).first()
  await expect(row(/^Sommerfest/)).toHaveText(/Sommerfest\s*−900,00\s*7\s000,00\s*−7\s900,00/)
  await expect(row(/^Resultat/)).toHaveText(/−900,00\s*6\s500,00\s*−7\s400,00/)
  await expectSound(page)

  // It is then in the accounts, and on the page of the activity.
  await page.goto(`/${id}/reports?year=2026`)
  await expect(row(/^4010 Mat/)).toHaveText(/−900,00\s*−5\s500,00\s*4\s600,00\s*−8\s000,00/)
  await expectSound(page)
  await page.goto(`/${id}/activities/${party}?year=2026`)
  await expect(row(/^4010 Mat/)).toHaveText(/−900,00\s*−5\s000,00\s*4\s100,00/)
  await expectSound(page)
  // But not in those of a year without.
  await main.getByLabel('År').selectOption({ label: '2025/26' })
  await expect(page.getByRole('row', { name: /^4010 Mat/ })).toHaveText(/−8\s000,00\s*$/)
  await expect(page.getByRole('columnheader', { name: 'Budsjett' })).toHaveCount(0)

  // Someone else's change is not undone.
  await page.goto(`/${id}/reports/budget/edit?year=2026`)
  await expect(group('Sommerfest').getByLabel('Beløp')).toHaveCount(2)
  const report = (await (
    await page.request.get(`/api/organizations/${id}/reports/2026`)
  ).json()) as { budget: { category: string; activity: string | null; amount: number }[] }
  const was = report.budget.map((line) => ({ ...line, amount: Math.abs(line.amount) }))
  await send(page, 'PUT', `/api/organizations/${id}/years/2026/budget`, {
    lines: was.slice(1),
    was,
  })
  await group('Uten aktivitet').getByLabel('Beløp').fill('700')
  await main.getByRole('button', { name: 'Lagre' }).click()
  await expect(main.getByRole('alert')).toContainText('Noen andre har endret budsjettet')
  await main.getByRole('link', { name: 'Avbryt' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Forkast' }).click()

  // The next year can have one too, and one that is emptied is gone.
  await main.getByRole('link', { name: 'Endre' }).click()
  await expect(main.getByRole('button', { name: /^Fjern/ })).toHaveCount(2)
  while ((await main.getByRole('button', { name: /^Fjern/ }).count()) > 0) {
    await main
      .getByRole('button', { name: /^Fjern/ })
      .first()
      .click()
  }
  await expect(main.getByText('blir budsjettet slettet')).toBeVisible()
  await main.getByRole('button', { name: 'Lagre' }).click()
  await expect(main.getByText('Det er ikke laget budsjett for 2026/27.')).toBeVisible()
  await main.getByLabel('År').selectOption({ index: 0 })
  await expect(main.getByText(/^Det er ikke laget budsjett for/)).toBeVisible()
  await expect(main.getByRole('link', { name: 'Lag budsjett' })).toBeVisible()
})
