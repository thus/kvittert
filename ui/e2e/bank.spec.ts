import { readFile } from 'node:fs/promises'

import { expect, test, type Page } from '@playwright/test'

import { banner, elsewhere, expectSound, fillSignIn, goTo, invite, pick, PNG } from './pages.ts'

// Each builds on the one before.
test.describe.configure({ mode: 'serial' })

const run = Date.now().toString(36)
const bank = `Drift ${run}`
const vipps = `Vippskonto ${run}`
const club = `Fredagsklubb ${run}`
const pizza = `Pizza ${run}`
const juice = `Saft ${run}`
/** Of its outlays, by what they are called. */
const ids = new Map<string, string>()

/** An amount as shown, with any space between thousands. */
const shown = (text: string) => new RegExp(text.replaceAll(' ', '\\s'))
const row = (page: Page, text: string) => page.getByRole('listitem').filter({ hasText: text })

async function recordOutlay(page: Page, what: string, who: string, amount: string) {
  await page.goto('/')
  await page.getByRole('link', { name: 'Nytt utlegg' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Nytt utlegg' })).toBeVisible()
  await page
    .locator('input[type=file]')
    .setInputFiles({ name: 'kvittering.png', mimeType: 'image/png', buffer: PNG })
  await page.getByLabel('Dato').fill('2026-11-06')
  await pick(page.getByLabel('Utbetales fra'), bank)
  await page.getByLabel('Hva var det?').fill(what)
  await page.getByLabel('Hvem la ut?').fill(who)
  await page.getByLabel('Beløp').fill(amount)
  await pick(page.getByLabel('Kategori'), 'Mat og drikke')
  await pick(page.getByLabel('Aktivitet'), club)
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByRole('heading', { level: 1, name: what })).toBeVisible()
  ids.set(what, /FAU-\d+/.exec(await page.title())?.[0] ?? '')
}

test('has two accounts and an activity', async ({ page }) => {
  await page.goto('/')
  const me = (await (await page.request.get('/api/me')).json()) as {
    organizations: { id: string }[]
  }
  const path = `/api/organizations/${me.organizations[0]?.id ?? ''}`
  const post = async (route: string, data: object) => {
    const headers = { 'x-kvittert-request': '1' }
    const answer = await page.request.post(`${path}/${route}`, { data, headers })
    expect(answer.ok(), await answer.text()).toBe(true)
  }
  // Two that are free, below those that the application proposes to others at the same time.
  const books = (await (await page.request.get(`${path}/books`)).json()) as {
    accounts: { number: number }[]
  }
  const taken = books.accounts.map((account) => account.number).filter((each) => each < 1900)
  const number = Math.max(999, ...taken) + 1
  await post('accounts', { number, kind: 'bank', name: bank, opening: 500_000 })
  await post('accounts', { number: number + 1, kind: 'vipps', name: vipps, opening: 300_000 })
  await post('activities', { name: club, day: null })
})

test('records outlays, and that one is paid', async ({ page }) => {
  await page.goto('/entries/new?kind=outlay')
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByLabel('Hvem la ut?')).toHaveAccessibleDescription('Skriv hvem som la ut.')
  await expectSound(page)

  await recordOutlay(page, pizza, 'Marte Lunde', '640')
  await expect(page.getByText(`Marte Lunde skal ha 640,00 kr fra ${bank}.`)).toBeVisible()
  await expect(page.getByRole('row', { name: /Skyldige utlegg/ })).toContainText('640,00')
  await expectSound(page)
  await recordOutlay(page, juice, 'Jonas Strand', '85,50')

  await page.getByRole('button', { name: 'Registrer utbetaling' }).click()
  const dialog = page.getByRole('dialog', { name: 'Registrer utbetaling' })
  await dialog.getByLabel('Dato for betalingen').fill('2026-11-05')
  await dialog.getByRole('button', { name: 'Registrer utbetaling' }).click()
  await expect(dialog.getByLabel('Dato for betalingen')).toBeFocused()
  await expectSound(page)
  await dialog.getByLabel('Dato for betalingen').fill('2026-11-09')
  await dialog.getByRole('button', { name: 'Registrer utbetaling' }).click()
  await expect(dialog).toHaveCount(0)
  await expect(page.getByText(shown(`9. nov. 2026, ${bank}`))).toBeVisible()
  await expect(page.getByText(/må utbetalingen nulles ut først/)).toBeVisible()
  await expect(page.getByRole('button', { name: 'Null ut bilaget' })).toHaveCount(0)
  await expectSound(page)

  await goTo(page, 'Utlegg')
  const unpaid = page.getByRole('region', { name: 'Skal betales' })
  await expect(unpaid.getByRole('link', { name: pizza })).toBeVisible()
  await expect(unpaid.getByRole('link', { name: juice })).toHaveCount(0)
  await page.goto('/outlays?year=2026')
  const paid = page.getByRole('region', { name: 'Betalt' })
  await expect(paid.getByRole('link', { name: juice })).toBeVisible()
  await expectSound(page)
})

test('reverses a payment, and pays two at once', async ({ page }) => {
  await goTo(page, 'Utlegg')
  await page.getByRole('link', { name: juice }).click()
  await page.getByRole('definition').getByRole('link', { name: /^FAU-/ }).click()
  await expect(page.getByText(/FAU-\d+ · Utbetaling/)).toBeVisible()
  await expect(page.getByRole('link', { name: 'Rett', exact: true })).toHaveCount(0)
  await expectSound(page)
  await page.getByRole('button', { name: 'Null ut bilaget' }).click()
  await page.getByRole('dialog').getByLabel('Hvorfor?').fill('Feil dag')
  await page.getByRole('dialog').getByRole('button', { name: 'Null ut bilaget' }).click()
  await expect(page.getByText('Nullet ut', { exact: true })).toBeVisible()

  await goTo(page, 'Utlegg')
  for (const what of [pizza, juice]) {
    const id = ids.get(what) ?? ''
    await page.getByRole('checkbox', { name: `Velg ${id}`, exact: true }).check()
  }
  await expect(page.getByText('2 valgt, 725,50 kr')).toBeVisible()
  await expectSound(page)
  await page.getByRole('button', { name: 'Registrer utbetaling', exact: true }).click()
  await expect(page.getByRole('dialog').getByText('725,50')).toBeVisible()
  await expectSound(page)
  await page.getByRole('dialog').getByRole('button', { name: 'Avbryt' }).click()
})

const csv = (rows: string[]) => ({
  name: `utskrift ${run}.csv`,
  mimeType: 'text/csv',
  buffer: Buffer.from(['"Dato";"Forklaring";"Ut";"Inn"', ...rows].join('\r\n')),
})
const early = `"05.11.2026";"Kiwi ${run}";"120,00";""`

test('records what a file from the bank has', async ({ page }) => {
  await goTo(page, 'Bank')
  const file = page.locator('input[type=file]')
  await file.setInputFiles({ name: 'bok.csv', mimeType: '', buffer: Buffer.from('PK\u0003\u0004') })
  await expect(page.getByRole('dialog').getByRole('alert')).toContainText('Excel-fil')
  await page.getByRole('dialog').getByRole('button', { name: 'Avbryt' }).click()

  await file.setInputFiles(
    csv([
      early,
      `"10.11.2026";"Overføring ${ids.get(pizza) ?? ''} og ${ids.get(juice) ?? ''} ${run}";"725,50";""`,
      `"11.11.2026";"Vipps utbetaling ${run}";"";"2.970,00"`,
      `"12.11.2026";"Feilføring ${run}";"";"1,00"`,
    ]),
  )
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByText('Fant 4 transaksjoner.')).toBeVisible()
  await expect(dialog.getByRole('row', { name: /Vipps utbetaling/ })).toContainText(
    shown('2 970,00'),
  )
  await expect(dialog.getByRole('row', { name: /Kiwi/ })).toContainText('−120,00')
  await pick(dialog.getByLabel('Hvilken konto er filen fra?'), bank)
  // Without the day there is nothing to read.
  await dialog.getByLabel('Dato').selectOption({ label: 'Ingen' })
  await expect(dialog.getByText('Fant ingen transaksjoner.')).toBeVisible()
  await dialog.getByLabel('Dato').selectOption({ label: '1: Dato' })
  await expectSound(page)
  await dialog.getByRole('button', { name: 'Legg inn' }).click()
  await expect(page.getByRole('status').getByText('4 nye transaksjoner er lagt inn.')).toBeVisible()
  await expectSound(page)

  // The payment is known by its IDs.
  const payment = row(page, `Overføring ${ids.get(pizza) ?? ''}`)
  await expect(payment).toContainText(
    `Betaling av ${ids.get(pizza) ?? ''}, ${ids.get(juice) ?? ''}`,
  )
  await payment.getByRole('button', { name: /^Stemmer/ }).click()
  await expect(payment).toHaveCount(0)

  await row(page, `Kiwi ${run}`).getByRole('link', { name: /^Før/ }).click()
  await expect(page.getByText(`Fra banken: Kiwi ${run}`)).toBeVisible()
  const used = page.url()
  await expect(page.getByLabel('Beløp')).toHaveValue('120,00')
  await expect(page.getByLabel('Dato')).toHaveValue('2026-11-05')
  await page.getByLabel('Har ikke kvittering').check()
  await page.getByLabel('Hvorfor mangler kvitteringen?').fill('Borte')
  await pick(page.getByLabel('Kategori'), 'Mat og drikke')
  await expectSound(page)
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Bank' })).toBeVisible()
  await expect(page.getByRole('status').getByText(/^FAU-\d+ er ført\.$/)).toBeVisible()
  await expect(row(page, `Kiwi ${run}`)).toHaveCount(0)
  // Going back is not to record it twice.
  await page.goto(used)
  await expect(page.getByText('Transaksjonen er ført eller lagt til side')).toBeVisible()
  await page.getByRole('main').getByRole('link', { name: 'Bank' }).click()

  // Vipps keeps some of what it sends on.
  await row(page, `Vipps utbetaling ${run}`).getByRole('link', { name: /^Før/ }).click()
  await page.getByRole('button', { name: 'Overføring', exact: true }).click()
  await expect(page.getByLabel('Beløp som kom fram')).toHaveValue('2970,00')
  await expect(page.getByLabel('Til konto').locator('option:checked')).toContainText(bank)
  await pick(page.getByLabel('Fra konto'), vipps)
  await page.getByRole('button', { name: 'Legg til gebyr' }).click()
  await page.getByLabel('Beløp', { exact: true }).fill('30')
  await pick(page.getByLabel('Kategori'), 'Gebyrer')
  await expectSound(page)
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Bank' })).toBeVisible()

  await row(page, `Feilføring ${run}`)
    .getByRole('button', { name: /^Legg til side/ })
    .click()
  await expect(row(page, `Feilføring ${run}`)).toHaveCount(0)
  await page.getByRole('button', { name: /^Alle/ }).click()
  await expect(row(page, `Feilføring ${run}`)).toContainText('Lagt til side')
  await expectSound(page)

  await page.goto('/')
  const balance = page.locator('dl > div')
  await expect(balance.filter({ hasText: bank })).toContainText(shown('7 124,50 kr'))
  await expect(balance.filter({ hasText: vipps })).toHaveText(`${vipps}0,00 kr`)
})

test('takes in a file that overlaps, and undoes it', async ({ page }) => {
  await goTo(page, 'Bank')
  await page.locator('input[type=file]').setInputFiles({
    ...csv([early, `"13.11.2026";"Annet ${run}";"10,00";""`]),
    name: `ny ${run}.csv`,
  })
  await pick(page.getByRole('dialog').getByLabel('Hvilken konto er filen fra?'), bank)
  await page.getByRole('dialog').getByRole('button', { name: 'Legg inn' }).click()
  await expect(page.getByText('1 ny transaksjon er lagt inn. 1 var der fra før.')).toBeVisible()
  await expect(page.getByRole('button', { name: `Angre utskrift ${run}.csv` })).toHaveCount(0)
  await page.getByRole('button', { name: `Angre ny ${run}.csv` }).click()
  await expect(page.getByText(`ny ${run}.csv er tatt ut igjen.`)).toBeVisible()
  await expect(row(page, `Annet ${run}`)).toHaveCount(0)
})

test('has the accounts of the year', async ({ page }) => {
  await page.goto('/activities?year=2026')
  await expect(row(page, club)).toContainText('−725,50')
  await expectSound(page)

  await page.goto('/reports?year=2026')
  await expect(page.getByRole('heading', { level: 1, name: 'Regnskap 2026/27' })).toBeVisible()
  const balance = page.getByRole('region', { name: 'Balanse' })
  await expect(balance.getByRole('row', { name: new RegExp(bank) })).toContainText(
    shown('5 000,00\\s*7 124,50'),
  )
  await expect(
    page.getByRole('region', { name: 'Aktiviteter' }).getByRole('row', { name: club }),
  ).toContainText('−725,50')
  await expectSound(page)
  await page.emulateMedia({ media: 'print' })
  await expect(banner(page)).toBeHidden()
  await expect(page.getByText('Revisor')).toBeVisible()
  await page.emulateMedia({ media: 'screen' })

  await page.getByRole('button', { name: 'Hovedbok' }).click()
  await expect(
    page.getByRole('region', { name: bank }).getByRole('row', { name: /^Utgående/ }),
  ).toContainText(shown('7 124,50'))
  await expectSound(page)
  await page.getByRole('button', { name: 'Journal' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Journal 2026/27' })).toBeVisible()
  await expectSound(page)
  const saving = page.waitForEvent('download')
  await page.getByRole('button', { name: 'Regneark' }).click()
  const saved = await saving
  expect(saved.suggestedFilename()).toBe('Journal 2026-27.csv')
  const text = await readFile(await saved.path(), 'utf8')
  expect(text).toContain(`${ids.get(pizza) ?? ''};2026-11-06;${pizza};Marte Lunde;4010 Mat`)
})

/** A number that is right by its last digit, and another in each run. */
function bankNumber(nth: number): string {
  for (let number = 10_000_000_000 + ((Date.now() * 100 + nth * 20) % 80_000_000_000); ; number++) {
    const digits = String(number)
    const weights = [5, 4, 3, 2, 7, 6, 5, 4, 3, 2, 1]
    const sum = weights.reduce((sum, weight, at) => sum + weight * Number(digits[at]), 0)
    if (sum % 11 === 0) return digits
  }
}

/** The number of the bank account, once a file has told it. */
let known = ''
test('checks the balance against the bank, and knows its own accounts', async ({ page }) => {
  const [number, savingsNumber] = [bankNumber(1), bankNumber(2)]
  known = number
  await goTo(page, 'Oppsett')
  await page.getByRole('button', { name: 'Ny konto' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Type').selectOption({ label: 'Sparekonto' })
  await dialog.getByLabel('Navn').fill(`Buffer ${run}`)
  await dialog.getByLabel('Kontonummer').fill('12345678901')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(dialog.getByLabel('Kontonummer')).toBeFocused()
  await expect(dialog.getByText('Kontonummeret er ikke riktig.')).toBeVisible()
  await expectSound(page)
  await dialog.getByLabel('Kontonummer').fill(savingsNumber)
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(dialog).toHaveCount(0)

  // As DNB Bedrift writes it.
  const file = {
    name: `dnb ${run}.txt`,
    mimeType: 'text/plain',
    buffer: Buffer.from(
      [
        '"Konto";"Kontonavn"',
        `"${number}";"FAU"`,
        '"Inngående saldo";"Sum inn på konto";"Sum ut av konto";"Disponibelt beløp"',
        '"7.125,50";"500,00";"0,00";"7.625,50"',
        '"Bokført dato";"Forklarende tekst";"Status";"Transaksjonstype";"Rentedato";"Ut";"Inn"',
        `"20.11.2026";"Fra ${savingsNumber}";"B";"Kontoregulering";"20.11.2026";"";"500,00"`,
      ].join('\r\n'),
      'latin1',
    ),
  }
  await goTo(page, 'Bank')
  await page.locator('input[type=file]').setInputFiles(file)
  await pick(dialog.getByLabel('Hvilken konto er filen fra?'), bank)
  await expect(dialog.getByText('Appen husker kontonummeret')).toBeVisible()
  await expectSound(page)
  await dialog.getByRole('button', { name: 'Legg inn' }).click()
  await expect(page.getByText('1 ny transaksjon er lagt inn.')).toBeVisible()
  const balance = page.getByRole('article').filter({ hasText: bank })
  await expect(balance).toContainText('Stemmer ikke ennå')
  await expect(balance.getByRole('row', { name: /ikke ført \(1\)/ })).toContainText('500,00')
  await expect(balance.getByRole('row', { name: /^I banken/ })).toContainText(shown('7 625,50'))
  await expect(balance.getByRole('row', { name: /^Uforklart/ })).toHaveCount(0)
  await expectSound(page)

  await row(page, `Fra ${savingsNumber}`)
    .getByRole('button', { name: `Stemmer: Overføring mellom egne kontoer: Buffer ${run}` })
    .click()
  await expect(page.getByText('Overføringen er ført.')).toBeVisible()
  await expect(balance.getByRole('row', { name: /^I regnskapet/ })).toContainText(shown('7 624,50'))
  // What was set aside is all that is left.
  await page.getByRole('button', { name: /^Alle/ }).click()
  const wrong = row(page, `Feilføring ${run}`)
  await wrong.getByRole('button', { name: /^Ta fram igjen/ }).click()
  await wrong.getByRole('link', { name: /^Før/ }).click()
  await pick(page.getByLabel('Kategori'), 'Kiosk')
  await page.getByRole('button', { name: 'Før bilaget' }).click()
  await expect(balance.getByText('Stemmer', { exact: true })).toBeVisible()
  await expectSound(page)

  // The account is now known by its number, and is no other.
  await page.locator('input[type=file]').setInputFiles(file)
  await expect(
    dialog.getByLabel('Hvilken konto er filen fra?').locator('option:checked'),
  ).toContainText(bank)
  await pick(dialog.getByLabel('Hvilken konto er filen fra?'), `Buffer ${run}`)
  await dialog.getByRole('button', { name: 'Legg inn' }).click()
  await expect(dialog.getByRole('alert')).toContainText('Filen er fra en annen konto.')
  await dialog.getByRole('button', { name: 'Avbryt' }).click()
})

test('adds a file of several accounts to each of them', async ({ page }) => {
  // The number of one is known from the test above, and that of the other is not.
  const [number, unknown] = [known, bankNumber(3)]
  const club = `Klubb ${run}`
  await goTo(page, 'Oppsett')
  await page.getByRole('button', { name: 'Ny konto' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Navn').fill(club)
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(dialog).toHaveCount(0)

  await goTo(page, 'Bank')
  const rowOf = (of: string, day: string, text: string, out: string, into: string) =>
    `"${of}";"FAU";"NOK";"${day}";"${text} ${run}";"B";"Overføring";"${day}";"${out}";"${into}"`
  const file = (sum: string) => ({
    name: `flere ${run}.csv`,
    mimeType: 'text/csv',
    buffer: Buffer.from(
      [
        '"Konto";"Kontonavn"',
        `"${number}";"FAU"`,
        `"${unknown}";"Fredagsklubb"`,
        '"Sum inn på konto";"Sum ut av konto"',
        `"${sum}";"-80,00"`,
        '"Kontonummer";"Kontonavn";"Valuta";"Bokført dato";"Forklarende tekst";"Status";"Transaksjonstype";"Rentedato";"Ut";"Inn"',
        rowOf(number, '24.11.2026', 'Gave', '', '300,00'),
        rowOf(unknown, '25.11.2026', 'Saft', '-80,00', ''),
      ].join('\r\n'),
    ),
  })
  const upload = page.locator('input[type=file]')
  await upload.setInputFiles(file('999,00'))
  await expect(dialog.getByLabel(/^Hvilken konto er .* FAU\?/)).toBeFocused()
  await expect(dialog.getByText('Summene i filen stemmer ikke')).toBeVisible()
  await dialog.getByRole('button', { name: 'Avbryt' }).click()

  await upload.setInputFiles(file('300,00'))
  await expect(dialog.getByText('Fant 2 transaksjoner.')).toBeVisible()
  await expect(dialog.getByText('Summene i filen')).toHaveCount(0)
  // Nothing is added while it is not known which account each is on.
  await dialog.getByLabel('Kontonummer', { exact: true }).selectOption({ label: 'Ingen' })
  await expect(dialog.getByText('Filen er fra flere kontoer.')).toBeVisible()
  await expect(dialog.getByRole('button', { name: 'Legg inn' })).toHaveCount(0)
  await expectSound(page)
  await dialog.getByLabel('Kontonummer', { exact: true }).selectOption({ label: '1: Kontonummer' })
  const first = dialog.getByLabel(/^Hvilken konto er .* FAU\?/)
  const other = dialog.getByLabel(/^Hvilken konto er .* Fredagsklubb\?/)
  await expect(first.locator('option:checked')).toContainText(bank)
  await dialog.getByRole('button', { name: 'Legg inn' }).click()
  await expect(other).toBeFocused()
  await expect(other).toHaveAccessibleDescription(/Velg/)
  await pick(other, bank)
  await expect(dialog.getByText('Velg ulike kontoer.')).toHaveCount(2)
  await pick(other, club)
  await expect(dialog.getByText('Appen husker kontonummeret')).toBeVisible()
  const balance = dialog.getByLabel(/^Saldo i banken etter 25\. nov/)
  await balance.fill('mye')
  await dialog.getByRole('button', { name: 'Legg inn' }).click()
  await expect(balance).toBeFocused()
  await expectSound(page)
  await balance.fill('-80')
  await dialog.getByRole('button', { name: 'Legg inn' }).click()
  await expect(page.getByText('2 nye transaksjoner er lagt inn.')).toBeVisible()
  await expect(row(page, `Gave ${run}`)).toContainText(bank)
  await expect(row(page, `Saft ${run}`)).toContainText(club)
  await expect(
    page
      .getByRole('article')
      .filter({ hasText: club })
      .getByRole('row', { name: /^I banken/ }),
  ).toContainText('−80,00')
  await expectSound(page)

  // Both are known now, and one of them may be left out.
  await upload.setInputFiles(file('300,00'))
  await expect(other.locator('option:checked')).toContainText(club)
  await pick(first, 'Ikke ta med')
  await dialog.getByRole('button', { name: 'Legg inn' }).click()
  await expect(page.getByText('0 nye transaksjoner er lagt inn. 1 var der fra før.')).toBeVisible()
})

test('lets who may only look see it all', async ({ page, browser }) => {
  const link = await invite(page, `Revisor ${run}`, [])
  const viewer = await elsewhere(browser)
  await viewer.goto(link)
  await viewer.getByRole('link', { name: 'Logg inn med organisasjonskonto' }).click()
  await fillSignIn(viewer, 'vera')
  await goTo(viewer, 'Bank')
  await expect(viewer.getByRole('article').filter({ hasText: bank })).toBeVisible()
  await expect(viewer.getByRole('button', { name: 'Last opp fra banken' })).toHaveCount(0)
  await expect(viewer.getByRole('button', { name: /^Legg til side|^Stemmer/ })).toHaveCount(0)
  await goTo(viewer, 'Utlegg')
  await expect(viewer.getByRole('checkbox')).toHaveCount(0)
  await goTo(viewer, 'Aktiviteter')
  await expect(viewer.getByRole('button', { name: 'Ny aktivitet' })).toHaveCount(0)
  await viewer.goto('/reports?year=2026')
  await expect(viewer.getByRole('heading', { level: 1, name: 'Regnskap 2026/27' })).toBeVisible()
})
