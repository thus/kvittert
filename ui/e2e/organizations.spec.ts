import { expect, test, type Page } from '@playwright/test'

import { banner, elsewhere, expectSound, fillSignIn } from './pages.ts'

// Of Tone, who may make organizations as Ada, for Ada to stay in one alone.
test.use({ storageState: { cookies: [], origins: [] } })
test.describe.configure({ mode: 'serial' })

const run = Date.now().toString(36)
const [lia, bakken] = [`FAU Lia ${run}`, `FAU Bakken ${run}`]

async function signIn(page: Page, path = '/') {
  await page.goto(path)
  await fillSignIn(page, 'tone')
  await expect(banner(page).getByText('Tone Two')).toBeVisible()
}

test('makes two of its own, and keeps them apart', async ({ page }) => {
  await signIn(page, '/ledgers')
  await expectSound(page)
  const dialog = page.getByRole('dialog', { name: 'Nytt regnskap' })
  for (const name of [lia, `${lia} to`]) {
    await page.goto('/ledgers')
    await page.getByRole('button', { name: 'Nytt regnskap' }).click()
    await dialog.getByLabel('Navn på organisasjonen').fill(name)
    await dialog.getByLabel('Jeg').check()
    await expect(dialog.getByLabel('Hvem er den til?')).toHaveCount(0)
    await dialog.getByRole('button', { name: 'Opprett' }).click()
    await expect(page.getByText('Du er den eneste som har tilgang.')).toBeVisible()
    await expect(banner(page).getByText(name, { exact: true })).toBeVisible()
  }
  await expectSound(page)

  // With seolavl, one chooses.
  await page.goto('/')
  await expect(page.getByRole('heading', { level: 1, name: 'Alle regnskap' })).toBeVisible()
  await expectSound(page)
  await page.getByRole('main').getByRole('link', { name: lia, exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: lia, exact: true })).toBeVisible()
  const first = page.url()
  await banner(page).getByRole('link', { name: 'Bilag', exact: true }).click()
  await expect(page).toHaveURL(`${first}entries`)
  await page.reload()
  await expect(banner(page).getByText(lia, { exact: true })).toBeVisible()
  await banner(page).getByRole('link', { name: 'Kvittert', exact: true }).click()
  await expect(page).toHaveURL(first)

  await banner(page).getByRole('link', { name: 'Alle regnskap' }).click()
  await page
    .getByRole('main')
    .getByRole('link', { name: `${lia} to` })
    .click()
  await expect(page.getByRole('heading', { level: 1, name: `${lia} to` })).toBeVisible()
  expect(page.url()).not.toBe(first)
  await page.goBack()
  await page.goBack()
  await expect(page.getByRole('heading', { level: 1, name: lia, exact: true })).toBeVisible()
  // One that says none is of neither.
  await page.goto('/entries')
  await expect(page.getByRole('heading', { name: 'Finnes ikke' })).toBeVisible()
})

test('makes one for someone else, and is then out of it', async ({ page, browser }) => {
  await signIn(page, '/ledgers')
  await page.getByRole('button', { name: 'Nytt regnskap' }).click()
  const dialog = page.getByRole('dialog')
  const name = dialog.getByLabel('Navn på organisasjonen')
  await expect(name).toBeFocused()
  await dialog.getByRole('button', { name: 'Opprett' }).click()
  await expect(name).toHaveAccessibleDescription(/^Fyll ut navnet\./)
  await name.fill(bakken)
  await expect(dialog.getByLabel('Hvem er den til?')).not.toHaveAttribute('aria-invalid', 'true')
  await dialog.getByRole('button', { name: 'Opprett' }).click()
  await expect(dialog.getByLabel('Hvem er den til?')).toBeFocused()
  await expect(dialog.getByLabel('Hvem er den til?')).toHaveAccessibleDescription(/^Fyll ut/)
  await expectSound(page)
  await dialog.getByLabel('Hvem er den til?').fill('Liv fra Bakken')
  await dialog.getByRole('button', { name: 'Opprett' }).click()
  await expect(dialog.getByRole('heading', { name: 'Lenke til Liv fra Bakken' })).toBeVisible()
  await expect(dialog.getByLabel('Lenke', { exact: true })).toBeFocused()
  await expectSound(page)
  await dialog.getByRole('button', { name: 'Lukk' }).click()

  const waiting = page.getByRole('region', { name: 'Venter på administrator' })
  const row = waiting.getByRole('listitem').filter({ hasText: bakken })
  await expect(row).toContainText('Lenke til Liv fra Bakken')
  await expectSound(page)
  await row.getByRole('button', { name: `Ny lenke til ${bakken}` }).click()
  await expect(dialog.getByLabel('Hvem er den til?')).toHaveValue('Liv fra Bakken')
  await dialog.getByRole('button', { name: 'Lag lenke' }).click()
  const link = await dialog.getByLabel('Lenke', { exact: true }).inputValue()
  await dialog.getByRole('button', { name: 'Lukk' }).click()

  const olav = await elsewhere(browser)
  await olav.goto(link)
  await olav.getByRole('link', { name: 'Logg inn med organisasjonskonto' }).click()
  await fillSignIn(olav, 'olav')
  await expect(olav.getByRole('main').getByText(bakken).first()).toBeVisible()
  const response = await olav.request.get('/api/me')
  const me = (await response.json()) as { organizations: { id: string; name: string }[] }
  const id = me.organizations.find((each) => each.name === bakken)?.id ?? ''
  await olav.goto(`/${id}/people`)
  await expect(olav.getByText('Du er den eneste som har tilgang.')).toBeVisible()

  await page.reload()
  await expect(page.getByRole('heading', { level: 1, name: 'Alle regnskap' })).toBeVisible()
  // All that is left of it here is how much room it takes.
  await expect(page.getByText(bakken)).toHaveCount(1)
  await expect(page.getByRole('link', { name: bakken })).toHaveCount(0)
  const storage = page.getByRole('region', { name: 'Regnskap i bruk' })
  const used = storage.getByRole('listitem').filter({ hasText: bakken })
  await expect(used).toContainText(/Opprettet .+Ingen kvitteringer/)
  await expect(storage.getByText(/^Hele databasen er på [\d,]+ MB\./)).toBeVisible()
  await expectSound(page)
  await olav.reload()
  await expect(olav.getByRole('region', { name: 'Plass brukt' })).toContainText(
    'Ingen kvitteringer',
  )
  // But for its name, which its administrators are told of.
  await used.getByRole('button', { name: `Endre navnet på ${bakken}` }).click()
  await dialog.getByLabel('Navn på organisasjonen').fill(`${bakken} skole`)
  await expectSound(page)
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(page.getByRole('status')).toHaveText('Navnet er endret.')
  await expect(used).toContainText(`${bakken} skole`)
  await expect(used.getByRole('button')).toBeFocused()
  await expectSound(page)
  await olav.reload()
  await expect(
    olav.getByText(`Endret fra «${bakken}» av Tone Two, som driver løsningen,`),
  ).toBeVisible()
  await expectSound(olav)
  await page.goto(`/${id}/entries`)
  await expect(page.getByRole('heading', { name: 'Finnes ikke' })).toBeVisible()
  // One is brought back to where one belongs, also from the address of another.
  await olav.goto('/00000000-0000-4000-8000-000000000000/entries')
  await olav.getByRole('main').getByRole('link').click()
  await expect(olav.getByRole('heading', { name: 'Finnes ikke' })).toHaveCount(0)
  await expect(olav.getByRole('main').getByText(bakken).first()).toBeVisible()
})

test('asks before what is written is lost by going to another', async ({ page }) => {
  await signIn(page, '/ledgers')
  await page.getByRole('main').getByRole('link', { name: lia, exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: lia, exact: true })).toBeVisible()
  // Who makes one is its administrator, and has yet to be its treasurer.
  const place = new URL(page.url()).pathname
  const { id } = (await (await page.request.get('/api/me')).json()) as { id: string }
  const roles = await page.request.put(`/api/organizations${place}members/${id}`, {
    data: { treasurer: true, administrator: true },
    headers: { 'x-kvittert-request': '1' },
  })
  expect(roles.ok()).toBe(true)
  await page.goto(`${place}entries/new?kind=expense`)
  const what = page.getByLabel('Hva var det?')
  await what.fill('Kaffe')
  const all = banner(page).getByRole('link', { name: 'Alle regnskap' })
  page.once('dialog', (dialog) => void dialog.dismiss())
  await all.click()
  await expect(what).toHaveValue('Kaffe')
  page.once('dialog', (dialog) => void dialog.accept())
  await all.click()
  await expect(page.getByRole('heading', { level: 1, name: 'Alle regnskap' })).toBeVisible()
})

test('deletes one that nobody came to', async ({ page }) => {
  await signIn(page, '/ledgers')
  await page.getByRole('button', { name: 'Nytt regnskap' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Navn på organisasjonen').fill(`Feil ${run}`)
  await dialog.getByLabel('Hvem er den til?').fill('Per')
  await dialog.getByRole('button', { name: 'Opprett' }).click()
  await dialog.getByRole('button', { name: 'Lukk' }).click()
  // Another name moves it in the list, and one stays at it.
  await page.getByRole('button', { name: 'Nytt regnskap' }).click()
  await dialog.getByLabel('Navn på organisasjonen').fill(`Gal ${run}`)
  await dialog.getByLabel('Hvem er den til?').fill('Per')
  await dialog.getByRole('button', { name: 'Opprett' }).click()
  await dialog.getByRole('button', { name: 'Lukk' }).click()
  const rows = page.getByRole('region', { name: 'Venter på administrator' }).getByRole('listitem')
  await expect(rows.filter({ hasText: run })).toHaveText([/^Feil/, /^Gal/])
  await page.getByRole('button', { name: `Endre navnet på Gal ${run}` }).click()
  await dialog.getByLabel('Navn på organisasjonen').fill(`Aller ${run}`)
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(rows.filter({ hasText: run })).toHaveText([/^Aller/, /^Feil/])
  await expect(page.getByRole('button', { name: `Endre navnet på Aller ${run}` })).toBeFocused()
  await page.getByRole('button', { name: `Slett Aller ${run}` }).click()
  await expect(page.getByRole('status')).toHaveText(`Aller ${run} er slettet.`)
  await page.getByRole('button', { name: `Slett Feil ${run}` }).click()
  await expect(page.getByRole('status')).toHaveText(`Feil ${run} er slettet.`)
  await expect(page.getByRole('button', { name: `Slett Feil ${run}` })).toHaveCount(0)
})

test('lets who is in one alone go straight to it', async ({ page }) => {
  await page.goto('/entries?year=2026')
  await fillSignIn(page, 'ada')
  await expect(page).toHaveURL(/\/[\da-f-]{36}\/entries\?year=2026$/)
})
