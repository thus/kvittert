import { expect, test, type Locator, type Page } from '@playwright/test'

import { banner, expectSound, fillSignIn, pick, PNG } from './pages.ts'

// Of organizations of Tone's own, from nothing.
test.use({ storageState: { cookies: [], origins: [] } })

const headers = { 'x-kvittert-request': '1' }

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

test('makes a category and an activity where they are chosen', async ({ page }) => {
  const { id, make } = await withNew(page)
  await make('accounts', { number: 1920, kind: 'bank', name: 'Drift', opening: 0 })
  await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  const dialog = page.getByRole('dialog')
  const category = page.getByLabel('Kategori', { exact: true })
  const activity = page.getByLabel('Aktivitet', { exact: true })
  const chosen = (field: Locator) => field.locator('option:checked')

  await page.goto(`/${id}/entries/new?kind=outlay`)
  await page.getByLabel('Hva var det?').fill('Ballonger')
  await page.getByLabel('Beløp').fill('120')
  await pick(category, 'Mat')
  await category.selectOption({ label: '+ Ny utgiftskategori' })
  await expect(dialog.getByRole('heading')).toHaveText('Ny utgiftskategori')
  await expect(dialog.getByLabel('Nummer')).toHaveValue('4020')
  await expectSound(page)
  // Nothing is changed by changing one's mind.
  await dialog.getByRole('button', { name: 'Avbryt' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(category).toBeFocused()
  await expect(chosen(category)).toHaveText('4010 Mat')

  await category.selectOption({ label: '+ Ny utgiftskategori' })
  await dialog.getByLabel('Navn').fill('Mat')
  await dialog.getByLabel('Navn').press('Enter')
  await expect(dialog.getByLabel('Navn')).toHaveAttribute('aria-invalid', 'true')
  await dialog.getByLabel('Navn').fill('Pynt')
  // It is chosen also if the accounts do not come again.
  await page.route('**/books', (route) => route.abort())
  await dialog.getByLabel('Navn').press('Enter')
  await expect(dialog).toHaveCount(0)
  await expect(chosen(category)).toHaveText('4020 Pynt')
  await expect(category).toBeFocused()
  await page.unroute('**/books')

  // The entry around is not sent with it, and has what was written.
  await expect(page.getByRole('main').locator('[aria-invalid="true"]')).toHaveCount(0)
  await activity.selectOption({ label: '+ Ny aktivitet' })
  await dialog.getByLabel('Navn').fill('Karneval')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(chosen(activity)).toHaveText('Karneval')
  await expect(chosen(category)).toHaveText('4020 Pynt')
  await expect(page.getByLabel('Hva var det?')).toHaveValue('Ballonger')
  await expectSound(page)

  await page.getByLabel('Hvem la ut?').fill('Marte Lunde')
  await page.getByLabel('Har ikke kvittering').check()
  await page.getByLabel('Hvorfor mangler kvitteringen?').fill('Borte')
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Ballonger' })).toBeVisible()
  await expect(page.getByRole('main').getByText('Karneval').first()).toBeVisible()
  await expect(page.getByRole('main').getByText('4020 Pynt').first()).toBeVisible()
})

test('makes a category and an activity while planning a year', async ({ page }) => {
  const { id, make } = await withNew(page)
  await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  const dialog = page.getByRole('dialog')

  await page.goto(`/${id}/reports/budget/edit?year=2026`)
  await page.getByLabel('Budsjetter en aktivitet').selectOption({ label: '+ Ny aktivitet' })
  await dialog.getByLabel('Navn').fill('Karneval')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  // It is added at once, and one goes on with its first category.
  const party = page.getByRole('group', { name: 'Karneval' })
  const category = party.getByLabel('Kategori')
  await expect(category).toBeFocused()
  await category.selectOption({ label: '+ Ny inntektskategori' })
  await dialog.getByLabel('Navn').fill('Billetter')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(category.locator('option:checked')).toHaveText('3010 Billetter')
  await party.getByLabel('Beløp').fill('1500')
  await expectSound(page)
  await page.getByRole('button', { name: 'Lagre' }).click()
  await expect(page.getByRole('row', { name: /Billetter/ }).first()).toContainText('1 500,00')
})

test('makes what is chosen only when asked to, and records nothing meanwhile', async ({ page }) => {
  const { id, make } = await withNew(page)
  await make('accounts', { number: 1920, kind: 'bank', name: 'Drift', opening: 0 })
  const dialog = page.getByRole('dialog')
  const categories = page.getByLabel('Kategori', { exact: true })
  const chosen = (field: Locator) => field.locator('option:checked')

  // Also the first category can be made in a budget, of either kind by the keys.
  await page.goto(`/${id}/reports/budget/edit?year=2026`)
  await page.getByRole('button', { name: 'Legg til kategori' }).click()
  await expect(categories).toBeFocused()
  await categories.press('ArrowDown')
  await expect(chosen(categories)).toHaveText('+ Ny inntektskategori')
  await categories.press('ArrowDown')
  await expect(chosen(categories)).toHaveText('+ Ny utgiftskategori')
  await expect(dialog).toHaveCount(0)
  await categories.press('Enter')
  await dialog.getByLabel('Navn').fill('Mat')
  await dialog.getByLabel('Navn').press('Enter')
  await expect(chosen(categories)).toHaveText('4010 Mat')
  await categories.press('ArrowDown')
  await categories.blur()
  await expect(chosen(categories)).toHaveText('4010 Mat')

  await page.goto(`/${id}/entries/new?kind=expense`)
  await page.getByLabel('Hva var det?').fill('Ballonger')
  await page.getByLabel('Beløp').fill('120')
  await pick(categories, 'Mat')
  await page.getByRole('button', { name: 'Del på flere' }).click()
  await page.getByLabel('Beløp').last().fill('30')

  // Made, though the answer never came: it is there to choose, and nothing else is changed.
  await page.route('**/categories', async (route) => {
    await route.fetch()
    await route.abort()
  })
  await categories.last().selectOption({ label: '+ Ny utgiftskategori' })
  await dialog.getByLabel('Navn').fill('Leie')
  await dialog.getByLabel('Navn').press('Enter')
  await expect(dialog.getByRole('alert')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await page.unroute('**/categories')
  await expect(chosen(categories.last())).toHaveText('Velg')
  await expect(categories.last().locator('option', { hasText: 'Leie' })).toHaveCount(1)
  await expect(chosen(categories.first())).toHaveText('4010 Mat')
  await pick(categories.last(), 'Leie')

  // One saves, and makes a category while the receipt is on its way.
  let arrive = () => {}
  const arrived = new Promise<void>((resolve) => (arrive = resolve))
  await page.route('**/receipts*', async (route) => {
    await arrived
    await route.continue()
  })
  await page
    .locator('input[type="file"]')
    .setInputFiles({ name: 'kvittering.png', mimeType: 'image/png', buffer: PNG })
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await categories.last().selectOption({ label: '+ Ny utgiftskategori' })
  const uploaded = page.waitForResponse('**/receipts*')
  arrive()
  expect((await uploaded).ok()).toBe(true)
  await dialog.getByLabel('Navn').fill('Pynt')
  await dialog.getByLabel('Navn').press('Enter')
  await expect(page.getByRole('heading', { level: 1, name: 'Ballonger' })).toBeVisible()
  await expect(page.getByRole('main').getByText(/Pynt/).first()).toBeVisible()
  await expect(page.getByRole('main').getByText(/Leie/)).toHaveCount(0)
})

test('changes the text of an entry, which stays the same one', async ({ page }) => {
  const { id, make } = await withNew(page)
  const bank = await make('accounts', { number: 1920, kind: 'bank', name: 'Drift', opening: 0 })
  const food = await make('categories', { number: 4010, kind: 'expense', name: 'Mat' })
  const entry = await make('entries', {
    ...{ id: crypto.randomUUID(), kind: 'outlay', day: '2026-10-01', description: 'Kafe' },
    ...{ party: 'Marthe', noReceipt: 'Borte', account: bank, receipts: [] },
    lines: [{ category: food, activity: null, amount: 9_900 }],
  })
  const main = page.getByRole('main')
  const dialog = page.getByRole('dialog')
  await page.goto(`/${id}/entries/${entry}`)
  await page.getByRole('button', { name: 'Endre tekst' }).click()
  await expect(dialog.getByLabel('Hva var det?')).toBeFocused()
  await dialog.getByLabel('Hva var det?').fill('Kaffe')
  await dialog.getByLabel('Lagt ut av').fill(' ')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(dialog.getByLabel('Lagt ut av')).toBeFocused()
  await expect(dialog.getByLabel('Lagt ut av')).toHaveAccessibleDescription('Skriv hvem som la ut.')
  await expectSound(page)
  await dialog.getByLabel('Lagt ut av').fill('Marte Lunde')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(page.getByRole('heading', { level: 1, name: 'Kaffe' })).toBeVisible()
  await expect(main.getByText(/^Teksten ble endret av Tone Two/)).toContainText(
    'Før: «Kafe», Lagt ut av: «Marthe»',
  )
  await expectSound(page)

  // So it does where one corrects, until one changes more than that.
  const correct = page.getByRole('link', { name: 'Rett', exact: true })
  await correct.click()
  await page.getByLabel('Hva var det?').fill('Kaffe og te')
  await page.getByLabel('Beløp').fill('99')
  await expectSound(page)
  await page.getByRole('button', { name: 'Lagre rettelsen' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Kaffe og te' })).toBeVisible()
  await expect(page).toHaveURL(`/${id}/entries/${entry}`)
  await expect(main.getByText(/^Teksten ble endret/)).toHaveCount(2)
  await correct.click()
  await page.getByLabel('Hva var det?').fill('Te')
  await page.getByLabel('Beløp').fill('98')
  // The answer is lost. It is not taken for a change of text as the amount is set back.
  await page.route('**/entries', async (route) => {
    if (route.request().method() !== 'POST') {
      await route.continue()
      return
    }
    await route.fetch()
    await route.abort()
  })
  const save = page.getByRole('button', { name: 'Lagre rettelsen' })
  await save.click()
  await expect(main.getByRole('alert')).toContainText('ikke sikkert om bilaget ble ført')
  await page.unroute('**/entries')
  await page.getByLabel('Beløp').fill('99')
  await expect(main.getByRole('alert')).toContainText('ikke sikkert om bilaget ble ført')
  await save.click()
  await expect(main.getByRole('link', { name: 'Åpne det som er ført' })).toBeVisible()
  await page.getByLabel('Beløp').fill('98')
  await save.click()
  await expect(page.getByRole('heading', { level: 1, name: 'Te', exact: true })).toBeVisible()
  await expect(main.getByText('Retter', { exact: true })).toBeVisible()
  await expect(main.getByText(/^Teksten ble endret/)).toHaveCount(0)
})

test('gives an organization another name', async ({ page }) => {
  const { id } = await withNew(page)
  const dialog = page.getByRole('dialog')
  const name = `FAU Myra ${Date.now().toString(36)}`
  await page.goto(`/${id}/people`)
  await page.getByRole('button', { name: 'Endre navnet' }).click()
  const field = dialog.getByLabel('Navn på organisasjonen')
  await field.fill(' ')
  await field.press('Enter')
  await expect(field).toHaveAttribute('aria-invalid', 'true')
  await expectSound(page)
  await field.fill(name)
  await field.press('Enter')
  await expect(page.getByText('Navnet er endret.')).toBeVisible()
  await expect(page.getByText(/^Endret fra «FAU Lia .+» av Tone Two \d/)).toBeVisible()
  await expect(banner(page).getByText(name, { exact: true })).toBeVisible()
  await expectSound(page)
  await page.reload()
  await expect(banner(page).getByText(name, { exact: true })).toBeVisible()
})

test('tells how much room the receipts take', async ({ page }) => {
  const { id } = await withNew(page)
  const upload = async (size: number) => {
    const data = Buffer.alloc(size)
    data.write('%PDF-1.7')
    const path = `/api/organizations/${id}/receipts?name=a.pdf`
    expect((await page.request.post(path, { data, headers })).ok()).toBe(true)
  }
  const storage = page.getByRole('region', { name: 'Plass brukt' })
  await upload(1024 * 1024)
  await page.goto(`/${id}/people`)
  await expect(storage.getByRole('listitem')).toHaveText(/^1\skvittering\s*1 MB$/)
  await upload(1024 * 512)
  await page.reload()
  await expect(storage.getByRole('listitem')).toHaveText(/^2\skvitteringer\s*1,5 MB$/)
  await expectSound(page)

  await page.setViewportSize({ width: 360, height: 740 })
  await page.goto('/ledgers')
  const inUse = page.getByRole('region', { name: 'Regnskap i bruk' })
  const row = inUse.getByRole('listitem').filter({ hasText: '2 kvitteringer' }).first()
  await expect(row).toContainText('1,5 MB')
  await expectSound(page)

  // The rest of the pages is there without it.
  await page.route('**/storage', (route) => route.abort())
  for (const [path, name, section] of [
    ['/ledgers', 'Nytt regnskap', inUse],
    [`/${id}/people`, 'Inviter', storage],
  ] as const) {
    await page.goto(path)
    await expect(page.getByRole('button', { name, exact: true })).toBeVisible()
    await expect(section).toBeVisible()
    await expect(section.getByRole('listitem')).toHaveCount(0)
    await expectSound(page)
  }
})
