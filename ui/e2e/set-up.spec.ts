import { expect, test } from '@playwright/test'

import { banner, expectSound, fillSignIn } from './pages.ts'

test('makes the organization, by who the configuration names', async ({ page }) => {
  // Where there is none yet, whichever address one has.
  await page.goto('/')
  await fillSignIn(page, 'ada')
  await expect(banner(page).getByText('Ada Admin')).toBeVisible()
  await page.context().storageState({ path: 'test-results/ada.json' })
  const me = (await (await page.request.get('/api/me')).json()) as { organizations: unknown[] }
  test.skip(me.organizations.length > 0, 'made by an earlier run on this stack')

  await expect(page.getByRole('heading', { level: 1, name: 'Kom i gang' })).toBeVisible()
  await expect(banner(page).getByRole('link', { name: 'Personer' })).toHaveCount(0)
  const name = page.getByLabel('Navn på organisasjonen')
  await page.getByRole('button', { name: 'Opprett' }).click()
  await expect(name).toBeFocused()
  await expect(name).toHaveAccessibleDescription(/^Fyll ut navnet\./)
  await expectSound(page)
  await name.fill('FAU Solbakken')
  await page.getByRole('button', { name: 'Opprett' }).click()

  await expect(page).toHaveURL(/^[^?]*\/[\da-f-]{36}\/people$/)
  await expect(page.getByText('Du er den eneste som har tilgang.')).toBeVisible()
  await expectSound(page)
  await banner(page).getByRole('link', { name: 'Kvittert', exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'FAU Solbakken' })).toBeVisible()
  await expect(page.getByText('Regnskapet føres av kassereren')).toBeVisible()
  await expectSound(page)

  // For the tests of the accounts (accounts.spec.ts).
  const made = (await (await page.request.get('/api/me')).json()) as {
    id: string
    organizations: { id: string }[]
  }
  const path = `/api/organizations/${made.organizations[0]?.id ?? ''}/members/${made.id}`
  const data = { treasurer: true, administrator: true }
  const answer = await page.request.put(path, { data, headers: { 'x-kvittert-request': '1' } })
  expect(answer.ok()).toBe(true)
  await page.goto('/settings')
  await expect(page.getByText('2910 Skyldige utlegg')).toBeVisible()
  await page.getByRole('button', { name: 'Legg til vanlige kategorier' }).click()
  await expect(page.getByText('7790 Annen utgift')).toBeVisible()
  await expectSound(page)
})
