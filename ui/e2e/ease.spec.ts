import { expect, test, type Page } from '@playwright/test'

import { banner, expectSound, fillSignIn } from './pages.ts'

// Of organizations of Tone's own, from nothing.
test.use({ storageState: { cookies: [], origins: [] } })

const headers = { 'x-ledger-request': '1' }

/** Sends `data`, and gives the ID of what it made. */
async function send(page: Page, method: 'POST' | 'PUT', path: string, data: object) {
  const answer = await page.request.fetch(path, { method, data, headers })
  expect(answer.ok(), await answer.text()).toBe(true)
  return answer.status() === 204 ? '' : ((await answer.json()) as { id: string }).id
}

/** Signed in as Tone, with an organization that has nothing. */
async function withNew(page: Page) {
  await page.goto('/ledgers')
  await fillSignIn(page, 'tone')
  await expect(banner(page).getByText('Tone Two')).toBeVisible()
  const name = `FAU Lia ${Date.now().toString(36)}`
  const id = await send(page, 'POST', '/api/organizations', { name })
  const path = `/api/organizations/${id}`
  const people = (await (await page.request.get(`${path}/people`)).json()) as {
    members: { id: string }[]
  }
  const roles = { treasurer: true, administrator: true }
  await page.request.put(`${path}/members/${people.members[0]?.id ?? ''}`, { data: roles, headers })
  const make = (what: string, data: object) => send(page, 'POST', `${path}/${what}`, data)
  return { id, make }
}

test('tells the treasurer what to begin with, until it is done', async ({ page }) => {
  const { id, make } = await withNew(page)
  const steps = page.getByRole('region', { name: 'Kom i gang' }).getByRole('listitem')
  await page.goto(`/${id}/`)
  await expect(steps).toHaveCount(4)
  await expect(steps.filter({ hasText: 'Ferdig' })).toHaveCount(0)
  await expectSound(page)

  const bank = await make('accounts', { number: 1920, kind: 'bank', name: 'Drift', opening: 0 })
  const food = await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  await page.reload()
  await expect(steps.filter({ hasText: 'Ferdig' })).toHaveCount(2)
  await expectSound(page)

  await make('entries', {
    ...{ id: crypto.randomUUID(), kind: 'expense', day: '2026-10-01', description: 'Kaffe' },
    ...{ party: null, noReceipt: 'Borte', account: bank, receipts: [] },
    lines: [{ category: food, activity: null, amount: 9_900 }],
  })
  await page.reload()
  await expect(page.getByRole('heading', { name: '2026/27 så langt' })).toBeVisible()
  await expect(page.getByRole('row', { name: /^Resultat/ })).toHaveText(/−99,00/)
  await expect(steps).toHaveCount(0)
  await expectSound(page)
})

test('knows what was used the last time, and confirms all suggestions at once', async ({
  page,
}) => {
  const { id, make } = await withNew(page)
  const bank = await make('accounts', { number: 1920, kind: 'bank', name: 'Drift', opening: 0 })
  const vipps = await make('accounts', { number: 1970, kind: 'vipps', name: 'Vipps', opening: 0 })
  const food = await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  const outlay = (party: string, amount: number) =>
    make('entries', {
      ...{ id: crypto.randomUUID(), kind: 'outlay', day: '2026-10-01', description: 'Kaker' },
      ...{ party, noReceipt: 'Borte', account: bank, receipts: [] },
      lines: [{ category: food, activity: null, amount }],
    })
  await outlay('Marte Lunde', 20_000)
  await outlay('Jonas Vik', 30_000)

  await page.goto(`/${id}/entries/new?kind=outlay`)
  await expect(page.getByLabel('Utbetales fra')).toHaveValue(bank)
  const names = page.locator('datalist option')
  await expect(names).toHaveCount(2)
  await expect(names.first()).toHaveAttribute('value', 'Jonas Vik')
  // Of what there is none of yet, nothing is guessed.
  await page.getByRole('button', { name: 'Inntekt' }).click()
  await expect(page.getByLabel('Til konto')).toHaveValue('')
  // What one chose oneself stays.
  await page.getByLabel('Til konto').selectOption(vipps)
  await page.getByRole('button', { name: 'Utgift' }).click()
  await expect(page.getByLabel('Fra konto')).toHaveValue(vipps)
  await page.getByRole('button', { name: 'Overføring' }).click()
  await expect(page.getByRole('button', { name: 'Legg til kvittering' })).toBeVisible()
  await expectSound(page)

  const line = (description: string, amount: number) => ({ day: '2026-10-05', description, amount })
  await make('bank', {
    file: 'bank.csv',
    accounts: [
      {
        ...{ account: bank, balance: null },
        lines: [
          line('Til: Marte Lunde', -20_000),
          line('Til: Jonas Vik', -30_000),
          line('Gebyr', -500),
        ],
      },
    ],
  })
  await page.goto(`/${id}/bank`)
  await page.getByRole('button', { name: 'Bekreft alle forslag (2)' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('listitem')).toHaveCount(2)
  await expectSound(page)
  // Looked at only, nothing is done.
  await dialog.getByRole('button', { name: 'Avbryt' }).click()
  await expect(page.getByRole('button', { name: 'Å føre (3)' })).toBeVisible()
  await page.getByRole('button', { name: 'Bekreft alle forslag (2)' }).click()
  await dialog.getByRole('button', { name: 'Bekreft alle forslag (2)' }).click()
  await expect(page.getByText('2 transaksjoner er ferdig ført.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Å føre (1)' })).toBeVisible()
  await expect(page.getByRole('button', { name: /^Bekreft alle/ })).toHaveCount(0)
})

/** Neither a table nor an amount in one is wider than there is room for. */
async function expectWhole(page: Page) {
  const wide = await page
    .locator('.scrolled, .amount')
    .evaluateAll((all) =>
      all
        .filter((each) => each.scrollWidth > each.clientWidth)
        .map((each) => [each.textContent, each.scrollWidth, each.clientWidth]),
    )
  expect(wide).toEqual([])
}

test('has on phones all that is in the reports, and a menu', async ({ page }) => {
  const { id, make } = await withNew(page)
  await page.request.put(`/api/organizations/${id}/settings`, {
    data: { prefix: 'FAU', begins: '2025-08-01' },
    headers,
  })
  const bank = await make('accounts', { number: 1920, kind: 'bank', name: 'Drift', opening: 0 })
  const food = await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  await make('entries', {
    ...{ id: crypto.randomUUID(), kind: 'expense', day: '2026-10-01', description: 'Kaffe' },
    ...{ party: 'Kiwi', noReceipt: 'Borte', account: bank, receipts: [] },
    lines: [{ category: food, activity: null, amount: 12_345_600 }],
  })
  await make('entries', {
    ...{ id: crypto.randomUUID(), kind: 'expense', day: '2026-06-01', description: 'Kaffe' },
    ...{ party: null, noReceipt: 'Borte', account: bank, receipts: [] },
    lines: [{ category: food, activity: null, amount: 12_345_600 }],
  })
  await send(page, 'PUT', `/api/organizations/${id}/years/2026/budget`, {
    ...{ was: [], lines: [{ category: food, activity: null, amount: 30_000_000 }] },
  })
  await page.setViewportSize({ width: 360, height: 740 })
  for (const kind of ['ledger', 'journal']) {
    await page.goto(`/${id}/reports?kind=${kind}`)
    const amount = page.getByRole('cell', { name: /123\s456,00/ }).first()
    await expect(amount).toBeInViewport({ ratio: 1 })
    await expect(page.getByRole('link', { name: 'FAU-1' }).first()).toBeVisible()
    await expectWhole(page)
    await expectSound(page)
  }
  // With a budget and the year before as well, which is as much as there is.
  await page.goto(`/${id}/reports?year=2026`)
  await expect(page.getByRole('row', { name: /4010 Mat.*123.456,00/ }).first()).toBeVisible()
  await expectWhole(page)
  await expectSound(page)

  // The page one is on is in view in the menu, which is wider than the phone.
  await page.goto(`/${id}/people`)
  const on = banner(page).getByRole('link', { name: 'Personer' })
  await expect(on).toBeInViewport({ ratio: 1 })
  const out = banner(page).getByRole('button', { name: 'Logg ut' })
  await expect(out).toBeHidden()
  await banner(page).getByRole('button', { name: 'Meny' }).click()
  await expect(out).toBeVisible()
  await expectSound(page)
  await banner(page).getByRole('button', { name: 'English' }).click()
  await expect(banner(page).getByRole('button', { name: 'Norsk' })).toBeFocused()
  await banner(page).getByRole('button', { name: 'Norsk' }).click()
  await expect(out).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(out).toBeHidden()
  await expect(banner(page).getByRole('button', { name: 'Meny' })).toBeFocused()
})

test('confirms what is moved from both accounts, and tells how far it came', async ({ page }) => {
  const { id, make } = await withNew(page)
  const account = (number: number, name: string, bankNumber: string) =>
    make('accounts', { ...{ number, kind: 'bank', name, bankNumber }, opening: 0 })
  const bank = await account(1920, 'Drift', '12345678903')
  const buffer = await account(1930, 'Buffer', '12345678911')
  const food = await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  const bought = (description: string, amount: number) =>
    make('entries', {
      ...{ id: crypto.randomUUID(), kind: 'expense', day: '2026-10-05', description },
      ...{ party: null, noReceipt: 'Borte', account: bank, receipts: [] },
      lines: [{ category: food, activity: null, amount }],
    })
  await bought('Kaffe', 9_900)
  const line = (description: string, amount: number, day = '2026-10-05') => ({
    ...{ day, description, amount },
  })
  await make('bank', {
    file: 'bank.csv',
    accounts: [
      {
        ...{ account: bank, balance: null },
        lines: [line('Til 1234 56 78911', -50_000), line('Kiwi', -9_900, '2026-10-04')],
      },
      { account: buffer, balance: null, lines: [line('Fra 1234 56 78903', 50_000)] },
    ],
  })
  await page.goto(`/${id}/bank`)
  const all = page.getByRole('button', { name: /^Bekreft alle forslag/ })
  await all.click()
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /^Bekreft alle/ })
    .click()
  await expect(page.getByText('3 transaksjoner er ferdig ført.')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Å føre (0)' })).toBeVisible()
  // The money is moved once.
  await page.goto(`/${id}/entries`)
  await expect(page.getByRole('row', { name: /Fra Drift til Buffer/ })).toHaveCount(1)

  // One is refused after another is recorded.
  await bought('Te', 1_100)
  await bought('Saft', 2_200)
  await make('bank', {
    file: 'mer.csv',
    accounts: [
      { account: bank, balance: null, lines: [line('Kiwi te', -1_100), line('Kiwi saft', -2_200)] },
    ],
  })
  let calls = 0
  await page.route('**/bank/*', async (route) => {
    if (route.request().method() === 'PUT' && ++calls === 2) await route.abort()
    else await route.continue()
  })
  await page.goto(`/${id}/bank`)
  await all.click()
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /^Bekreft alle/ })
    .click()
  await expect(page.getByText('1 av 2 er ferdig ført. Se over resten.')).toBeVisible()
  await expect(page.getByRole('main').getByRole('alert')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Å føre (1)' })).toBeVisible()
})

test('keeps why there is no receipt as an entry is corrected', async ({ page }) => {
  const { id, make } = await withNew(page)
  const bank = await make('accounts', { number: 1920, kind: 'bank', name: 'Drift', opening: 0 })
  const food = await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  const entry = await make('entries', {
    ...{ id: crypto.randomUUID(), kind: 'expense', day: '2026-10-01', description: 'Kaffe' },
    ...{ party: null, noReceipt: 'Borte', account: bank, receipts: [] },
    lines: [{ category: food, activity: null, amount: 9_900 }],
  })
  await page.goto(`/${id}/entries/${entry}/correct`)
  await expect(page.getByLabel('Har ikke kvittering')).toBeChecked()
  await expect(page.getByLabel('Hvorfor mangler kvitteringen?')).toHaveValue('Borte')
})
