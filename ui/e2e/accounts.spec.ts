import { readFile } from 'node:fs/promises'

import { expect, test, type Page } from '@playwright/test'

import {
  banner,
  elsewhere,
  expectSound,
  fillSignIn,
  goTo,
  group,
  invite,
  pick,
  PNG,
} from './pages.ts'

// Each builds on the one before. Ada is made the treasurer by set-up.spec.ts.
test.describe.configure({ mode: 'serial' })

/** For what an earlier run on the same stack made to be in nobody's way. */
const run = Date.now().toString(36)
const bank = `Brukskonto ${run}`
const fair = `Høstfest ${run}`
const sausages = `Pølser og pynt ${run}`
const balance = (page: Page) => page.getByRole('main').locator('dl > div').filter({ hasText: bank })
/** The ID of the entry shown. */
const shownId = async (page: Page) =>
  /FAU-\d+/.exec((await page.title()).replace(/\s/g, ' '))?.[0] ?? ''

test('sets up accounts, categories and an activity', async ({ page }) => {
  await goTo(page, 'Oppsett')
  await page.getByRole('button', { name: 'Ny konto' }).click()
  const dialog = page.getByRole('dialog', { name: 'Ny konto' })
  await expect(dialog.getByLabel('Navn')).toBeFocused()
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(dialog.getByLabel('Navn')).toHaveAccessibleDescription('Fyll ut navnet.')
  await dialog.getByLabel('Navn').fill(bank)
  const opening = dialog.getByLabel('Saldo ved starten av 1. aug. 2026')
  await opening.fill('mye')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(opening).toBeFocused()
  await expectSound(page)
  await opening.fill('1 000,50')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(
    group(page, /^Kontoer/)
      .getByText(/Startet med 1\s000,50 kr/)
      .first(),
  ).toBeVisible()

  // A number that another has is refused, and one of another kind.
  await page.getByRole('button', { name: 'Ny utgiftskategori' }).click()
  const category = page.getByRole('dialog', { name: 'Ny utgiftskategori' })
  await category.getByLabel('Navn').fill(`Buss ${run}`)
  const number = category.getByLabel('Nummer')
  const free = await number.inputValue()
  for (const [wrong, why] of [
    ['4010', /har det nummeret/],
    ['1920', /passer ikke/],
  ] as const) {
    await number.fill(wrong)
    await category.getByRole('button', { name: 'Lagre' }).click()
    await expect(number).toHaveAccessibleDescription(why)
    await expect(number).toBeFocused()
  }
  await expectSound(page)
  await number.fill(free)
  await category.getByRole('button', { name: 'Lagre' }).click()
  await expect(page.getByText(`${free} Buss ${run}`)).toBeVisible()

  // It can be deleted as long as nothing is recorded with it.
  await page.getByRole('button', { name: `Endre Buss ${run}` }).click()
  const unused = page.getByRole('dialog', { name: `Endre Buss ${run}` })
  await expectSound(page)
  await unused.getByRole('button', { name: 'Slett' }).click()
  await expect(page.getByRole('status').filter({ hasText: 'er slettet' })).toHaveText(
    `Buss ${run} er slettet.`,
  )
  await expect(page.getByText(`${free} Buss ${run}`)).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Legg til vanlige kategorier' })).toHaveCount(0)
  await expect(page.getByRole('heading', { name: 'Kategorier' })).toBeFocused()
  await expectSound(page)

  await goTo(page, 'Aktiviteter')
  await page.getByRole('button', { name: 'Ny aktivitet' }).click()
  await page.getByRole('dialog').getByLabel('Navn').fill(fair)
  await page.getByRole('dialog').getByLabel('Dato').fill('2026-10-16')
  await page.getByRole('dialog').getByRole('button', { name: 'Lagre' }).click()
  await expect(page.getByRole('link', { name: fair })).toBeVisible()
  await expectSound(page)
})

test('records an expense with its receipt, split in two', async ({ page }) => {
  await page.goto('/')
  await page.getByRole('link', { name: 'Nytt bilag' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Nytt utlegg' })).toBeVisible()
  await page.getByRole('button', { name: 'Utgift', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Nytt bilag' })).toBeVisible()
  await expectSound(page)
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByLabel('Har ikke kvittering')).toBeFocused()
  await page.getByLabel('Har ikke kvittering').check()
  await expect(page.getByLabel('Hvorfor mangler kvitteringen?')).toHaveAccessibleDescription(
    /^Skriv/,
  )
  await expect(page.getByLabel('Beløp')).toHaveAccessibleDescription(/249,50/)
  await expectSound(page)

  const files = page.locator('input[type=file]')
  await files.setInputFiles([
    { name: 'pølser.png', mimeType: 'image/png', buffer: PNG },
    { name: 'side.html', mimeType: 'text/html', buffer: Buffer.from('<p>') },
  ])
  await expect(page.getByRole('link', { name: 'pølser.png' })).toBeVisible()
  await expect(page.getByText('side.html: Filen er verken PDF')).toBeVisible()
  // With a receipt, nobody asks why there is none.
  await expect(page.getByLabel('Har ikke kvittering')).toHaveCount(0)

  await page.getByLabel('Dato').fill('2026-07-31')
  await expect(page.getByLabel('Dato')).toHaveAccessibleDescription(/fra 1\. aug\. 2026/)
  await page.getByLabel('Dato').fill('2026-10-14')
  await pick(page.getByLabel('Fra konto'), bank)
  await page.getByLabel('Hva var det?').fill(sausages)
  await page.getByLabel('Betalt til').fill('Liv Leaving')
  await page.getByLabel('Beløp').fill('200')
  await pick(page.getByLabel('Kategori'), 'Mat og drikke')
  await pick(page.getByLabel('Aktivitet'), fair)
  await page.getByRole('button', { name: 'Del på flere' }).click()
  const second = page.getByRole('group', { name: 'Del 2' })
  await expect(second.getByLabel('Beløp')).toBeFocused()
  await second.getByLabel('Beløp').fill('50,50')
  await pick(second.getByLabel('Kategori'), 'Utstyr')
  await expect(page.getByText('Sum 250,50 kr')).toBeVisible()
  await expectSound(page)

  // It is not lost by a wrong click.
  await banner(page).getByRole('link', { name: 'Oversikt' }).click()
  const asked = page.getByRole('dialog', { name: 'Forkaste det du har skrevet?' })
  await asked.getByRole('button', { name: 'Fortsett å skrive' }).click()
  await page.getByRole('button', { name: 'Før bilaget' }).click()

  await expect(page.getByText(/^FAU-\d+ er ført\./)).toBeVisible()
  await expect(page.getByRole('heading', { level: 1, name: sausages })).toBeVisible()
  await expect(page.getByText('−250,50 kr')).toBeVisible()
  await expectSound(page)
  const receipt = page.getByRole('link', { name: 'pølser.png' })
  const answer = await page.request.get((await receipt.getAttribute('href')) ?? '')
  expect(answer.headers()['content-type']).toBe('image/png')
  expect(await answer.body()).toEqual(PNG)

  await page.goto('/')
  await expect(balance(page)).toContainText('750,00 kr')
  await expectSound(page)
})

test('deletes an account and an activity that nothing is of', async ({ page }) => {
  await goTo(page, 'Oppsett')
  const spare = `Reserve ${run}`
  await page.getByRole('button', { name: 'Ny konto' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Navn').fill(spare)
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await page.getByRole('button', { name: `Endre ${spare}` }).click()
  await dialog.getByRole('button', { name: 'Slett' }).click()
  await expect(page.getByText(`${spare} er slettet.`)).toBeVisible()
  await expect(page.getByRole('button', { name: `Endre ${spare}` })).toHaveCount(0)
  await expect(page.getByRole('heading', { name: 'Kontoer' })).toBeFocused()
  await expectSound(page)
  for (const kept of [bank, 'Skyldige utlegg']) {
    await page.getByRole('button', { name: `Endre ${kept}` }).click()
    await expect(dialog.getByRole('button', { name: 'Lagre' })).toBeVisible()
    await expect(dialog.getByRole('button', { name: 'Slett' })).toHaveCount(0)
    await dialog.getByRole('button', { name: 'Avbryt' }).click()
  }

  await goTo(page, 'Aktiviteter')
  const trip = `Tur ${run}`
  await page.getByRole('button', { name: 'Ny aktivitet' }).click()
  await dialog.getByLabel('Navn').fill(trip)
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await page.getByRole('link', { name: trip }).click()
  const toRecord = await page.getByRole('link', { name: 'Nytt utlegg' }).getAttribute('href')
  await page.getByRole('button', { name: `Endre ${trip}` }).click()
  await dialog.getByRole('button', { name: 'Slett' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Aktiviteter' })).toBeVisible()
  await expect(page.getByRole('status')).toHaveText(`${trip} er slettet.`)
  await expect(page.getByRole('link', { name: trip })).toHaveCount(0)
  await expectSound(page)
  // Not told of once one goes on, nor chosen where it was linked to.
  await page.getByRole('button', { name: 'Ny aktivitet' }).click()
  await dialog.getByRole('button', { name: 'Avbryt' }).click()
  await expect(page.getByRole('status')).toHaveCount(0)
  await page.goto(toRecord ?? '')
  await expect(page.getByLabel('Aktivitet')).toHaveValue('')
  await expect(page.getByLabel('Aktivitet').locator('option:checked')).toHaveCount(1)
  await goTo(page, 'Aktiviteter')
  await page.getByRole('link', { name: fair }).click()
  await page.getByRole('button', { name: `Endre ${fair}` }).click()
  await expect(dialog.getByRole('button', { name: 'Lagre' })).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Slett' })).toHaveCount(0)
})

test('keeps a category that is used', async ({ page }) => {
  await goTo(page, 'Oppsett')
  await page.getByRole('button', { name: 'Endre Mat og drikke' }).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByLabel('Ikke lenger i bruk')).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Slett' })).toHaveCount(0)
})

test('corrects it, and reverses what corrected it', async ({ page }) => {
  await page.goto(`/entries?year=all&q=${run}`)
  await page.getByRole('link', { name: sausages }).click()
  await expect(page.getByRole('heading', { level: 1, name: sausages })).toBeVisible()
  const wrong = await shownId(page)
  await page.getByRole('link', { name: 'Rett', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: `Rett ${wrong}` })).toBeVisible()
  await expect(page.getByRole('link', { name: 'pølser.png' })).toBeVisible()
  await page.getByLabel('Beløp').first().fill('300')
  await expectSound(page)
  await page.getByRole('button', { name: 'Lagre rettelsen' }).click()
  await expect(page.getByText('−350,50 kr')).toBeVisible()
  await expect(page.getByRole('link', { name: wrong })).toBeVisible()
  await page.getByRole('link', { name: wrong }).click()
  await expect(page.getByRole('main').getByText('Rettet', { exact: true })).toBeVisible()
  // What is corrected already is not again.
  await expect(page.getByRole('link', { name: 'Rett', exact: true })).toHaveCount(0)
  await expectSound(page)

  await page.goBack()
  await page.getByRole('button', { name: 'Null ut bilaget' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('button', { name: 'Null ut bilaget' }).click()
  await expect(dialog.getByLabel('Hvorfor?')).toHaveAccessibleDescription('Skriv hvorfor.')
  await dialog.getByLabel('Hvorfor?').fill('Ført to ganger')
  await expectSound(page)
  await dialog.getByRole('button', { name: 'Null ut bilaget' }).click()
  await expect(page.getByText('Nullet ut', { exact: true })).toBeVisible()
  await page.goto('/')
  await expect(balance(page)).toContainText(/1\s000,50 kr/)
})

test('records what an activity brings in, and finds it again', async ({ page }) => {
  await goTo(page, 'Bilag')
  await page.getByRole('link', { name: 'Nytt bilag' }).click()
  await page.getByRole('button', { name: 'Inntekt' }).click()
  await page.getByLabel('Dato').fill('2026-10-16')
  await pick(page.getByLabel('Til konto'), bank)
  await page.getByLabel('Hva var det?').fill(`Kiosk ${run}`)
  await page.getByLabel('Beløp').fill('1.200')
  await pick(page.getByLabel('Kategori'), 'Kiosk')
  await pick(page.getByLabel('Aktivitet'), fair)
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByText(/^1\s200,00 kr$/)).toBeVisible()
  // A receipt that turns up later.
  await page.locator('input[type=file]').setInputFiles(
    ['oppgjør.png', 'telling.png', 'feil.png'].map((name) => ({
      name,
      mimeType: 'image/png',
      buffer: PNG,
    })),
  )
  await page.getByRole('button', { name: 'Fjern feil.png' }).click()
  await expectSound(page)
  await page.getByRole('button', { name: /^Legg til på FAU-/ }).click()
  await expect(page.getByRole('status').getByText('Lagt til.')).toBeVisible()
  await page.reload()
  await expect(page.getByRole('link', { name: /\.png$/ })).toHaveText([
    'oppgjør.png',
    'telling.png',
  ])

  await page.goto('/activities?year=2026')
  await expect(page.getByRole('listitem').filter({ hasText: fair })).toContainText(/1\s200,00/)
  await page.getByRole('link', { name: fair }).click()
  await expect(page.getByRole('heading', { level: 1, name: fair })).toBeVisible()
  // Two that were reversed, what reversed them, and this.
  await expect(page.getByRole('table').last().getByRole('link')).toHaveCount(5)
  await expect(page.getByRole('row', { name: /^Resultat/ })).toContainText(/1\s200,00/)
  await expectSound(page)
  await page.goto('/entries?year=2026')
  await page.getByLabel('Aktivitet').selectOption({ label: `${fair} (16. okt. 2026)` })
  await expect(page.getByRole('status')).toHaveText('5 bilag')
  await expectSound(page)
  await page.getByLabel('Søk').fill('1.200')
  await expect(page.getByRole('status')).toHaveText('1 bilag')
  await page.getByLabel('Søk').fill('finnes ikke')
  await page.getByRole('button', { name: 'Vis alle' }).click()
  await expect(page.getByRole('link', { name: `Kiosk ${run}` })).toBeVisible()
})

test('saves a whole year, with its receipts, as one file', async ({ page }) => {
  await page.goto('/reports')
  const all = page.getByRole('button', { name: 'Alt med kvitteringer' })
  // All of it or nothing, with what the server said.
  let saves = 0
  page.on('download', () => saves++)
  await page.route('**/receipts/*', (route) => route.fulfill({ status: 502, body: '<h1>' }))
  await all.click()
  await expect(page.getByRole('alert')).toHaveText(
    'Filen med alt for 2026/27 ble ikke laget. Serveren svarer ikke. Prøv igjen.',
  )
  await expectSound(page)
  await page.unroute('**/receipts/*')

  // Not once one has gone elsewhere, where what is on its way is dropped.
  let go = () => {}
  const held = new Promise<void>((resolve) => {
    go = resolve
  })
  await page.route('**/receipts/*', async (route) => {
    await held
    await route.continue().catch(() => undefined)
  })
  await all.click()
  await expect(
    page.getByText(/^Lager en fil med alt for 2026\/27\. 0 av \d+ kvitteringer/),
  ).toBeVisible()
  await expect(all).toHaveAttribute('aria-disabled', 'true')
  await expectSound(page)
  const dropped = page.waitForEvent('requestfailed')
  await banner(page).getByRole('link', { name: 'Bilag' }).click()
  await dropped
  await banner(page).getByRole('link', { name: 'Rapporter' }).click()

  // The whole of it, also as another report is looked at meanwhile.
  await all.click()
  await expect(page.getByText(/0 av \d+ kvitteringer/)).toBeVisible()
  await page.getByRole('button', { name: 'Journal' }).click()
  const saving = page.waitForEvent('download')
  go()
  const saved = await saving
  expect(saved.suggestedFilename()).toBe('FAU Solbakken 2026-27.zip')
  await expect(page.getByRole('status').filter({ hasText: 'lastet ned' })).toHaveText(
    'Filen med alt for 2026/27 er lastet ned.',
  )
  expect(saves).toBe(1)
  const file = await readFile(await saved.path())
  for (const name of ['Årsregnskap', 'Hovedbok', 'Journal']) {
    expect(file.includes(`${name} 2026-27.csv`)).toBe(true)
  }
  expect(file.toString('utf8')).toMatch(new RegExp(`Kvitteringer/FAU-\\d+ ${sausages}\\.png`))
  // As it was uploaded.
  expect(file.includes(PNG)).toBe(true)
  expect(file.subarray(0, 4).toString()).toBe('PK\x03\x04')
})

test('does not take what was changed for what was recorded', async ({ page }) => {
  await page.goto('/entries/new?kind=expense')
  const name = `Kaffe ${run}`
  await page.getByLabel('Har ikke kvittering').check()
  await page.getByLabel('Hvorfor mangler kvitteringen?').fill('Borte')
  await pick(page.getByLabel('Fra konto'), bank)
  await page.getByLabel('Hva var det?').fill(name)
  await page.getByLabel('Beløp').fill('100')
  await pick(page.getByLabel('Kategori'), 'Mat og drikke')
  // It is recorded, but the answer never comes.
  await page.route('**/entries', async (route) => {
    await route.fetch()
    await route.abort()
  })
  const save = page.getByRole('button', { name: 'Før bilaget' })
  await save.click()
  await expect(page.getByRole('alert')).toContainText('ikke sikkert om bilaget ble ført')
  await page.unroute('**/entries')
  await page.getByLabel('Beløp').fill('150')
  await save.click()
  await expect(page.getByRole('alert')).toContainText('Dette ble ført forrige gang')
  await expectSound(page)
  await page.getByRole('link', { name: 'Åpne det som er ført' }).click()
  await expect(page.getByRole('heading', { level: 1, name })).toBeVisible()
  await expect(page.getByText('−100,00 kr')).toBeVisible()
})

test('records nothing that was discarded while a receipt was on its way', async ({ page }) => {
  await page.goto('/entries/new?kind=expense')
  const name = `Forkastet ${run}`
  await pick(page.getByLabel('Fra konto'), bank)
  await page.getByLabel('Hva var det?').fill(name)
  await page.getByLabel('Beløp').fill('100')
  await pick(page.getByLabel('Kategori'), 'Mat og drikke')
  let release = () => {}
  const held = new Promise<void>((resolve) => (release = resolve))
  await page.route('**/receipts?name=*', async (route) => {
    await held
    await route.continue()
  })
  await page
    .locator('input[type=file]')
    .setInputFiles({ name: 'sen.png', mimeType: 'image/png', buffer: PNG })
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await banner(page).getByRole('link', { name: 'Bilag' }).click()
  const asked = page.getByRole('dialog', { name: 'Forkaste det du har skrevet?' })
  await expect(asked).toBeVisible()
  // It comes while one is asked.
  release()
  await expect(page.locator('main').getByText('sen.png', { exact: true })).toBeVisible()
  await asked.getByRole('button', { name: 'Forkast', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Bilag' })).toBeVisible()
  await page.goto(`/entries?year=all&q=${encodeURIComponent(name)}`)
  await expect(page.getByRole('status')).toHaveText('0 bilag')
})

test('keeps a receipt that comes while others are added', async ({ page }) => {
  await page.goto(`/entries?year=all&q=${encodeURIComponent(`Kaffe ${run}`)}`)
  await page.getByRole('link', { name: `Kaffe ${run}` }).click()
  const files = page.locator('input[type=file]')
  const png = (name: string) => ({ name, mimeType: 'image/png', buffer: PNG })
  await files.setInputFiles(png('en.png'))
  let release = () => {}
  const held = new Promise<void>((resolve) => (release = resolve))
  await page.route(/\/entries\/[^/]+\/receipts$/, async (route) => {
    await held
    await route.continue()
  })
  const add = page.getByRole('button', { name: /^Legg til på FAU-/ })
  await add.click()
  await files.setInputFiles(png('to.png'))
  await expect(page.getByRole('link', { name: 'to.png' })).toBeVisible()
  release()
  await expect(page.getByRole('button', { name: 'Fjern en.png' })).toHaveCount(0)
  await add.click()
  await expect(add).toHaveCount(0)
  await page.reload()
  await expect(page.getByRole('link', { name: /\.png$/ })).toHaveText(['en.png', 'to.png'])
})

test('takes no picture for text that is pasted', async ({ page }) => {
  await page.goto('/entries/new?kind=expense')
  await expect(page.getByRole('heading', { level: 1, name: 'Nytt bilag' })).toBeVisible()
  const paste = (text: boolean) =>
    page.evaluate((text) => {
      const clipboardData = new DataTransfer()
      const png = Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
      clipboardData.items.add(new File([png], 'bilde.png', { type: 'image/png' }))
      if (text) clipboardData.setData('text/plain', '120')
      const event = new ClipboardEvent('paste', { clipboardData, bubbles: true, cancelable: true })
      return document.body.dispatchEvent(event)
    }, text)
  // Whether the browser is left to paste it itself.
  expect(await paste(true)).toBe(true)
  expect(await paste(false)).toBe(false)
  await expect(page.getByRole('link', { name: 'bilde.png' })).toHaveCount(1)
})

test('shows the accounts to who may only look', async ({ page, browser }) => {
  const link = await invite(page, `Innsyn ${run}`, [])
  const erin = await elsewhere(browser)
  await erin.goto(link)
  await erin.getByRole('link', { name: 'Logg inn med organisasjonskonto' }).click()
  await fillSignIn(erin, 'erin')
  await expect(erin.getByRole('heading', { name: 'Saldo' })).toBeVisible()
  await expect(erin.getByRole('link', { name: 'Nytt bilag' })).toHaveCount(0)
  await expect(banner(erin).getByRole('link', { name: 'Oppsett' })).toHaveCount(0)
  await erin.goto(`/entries?year=all&q=${run}`)
  await erin.getByRole('link', { name: `Kiosk ${run}` }).click()
  await expect(erin.getByRole('heading', { level: 1, name: `Kiosk ${run}` })).toBeVisible()
  await expect(erin.getByRole('button', { name: 'Null ut bilaget' })).toHaveCount(0)
  for (const path of ['/settings', '/entries/new']) {
    await erin.goto(path)
    await expect(erin.getByRole('heading', { name: 'Finnes ikke' })).toBeVisible()
  }
})
