import { expect, test, type Page } from '@playwright/test'

import { banner, expectSound, fillSignIn } from './pages.ts'

test.use({ storageState: { cookies: [], origins: [] } })

const status = (page: Page) => page.evaluate(async () => (await fetch('/api/me')).status)

test('signs in to where one was going, and out', async ({ page }) => {
  await page.goto('/people')
  await fillSignIn(page, 'ada')
  // Of the only organization there is.
  await expect(page).toHaveURL(/\/[\da-f-]{36}\/people$/)
  const cookies = await page.context().cookies()
  const session = cookies.find((cookie) => cookie.name === 'kvittert_session')
  expect(session).toMatchObject({ httpOnly: true, sameSite: 'Lax' })

  await page.getByRole('button', { name: 'Logg ut' }).click()
  await expect(page).toHaveURL('/signed-out')
  await expect(page.getByRole('heading', { name: 'Du er logget ut' })).toBeVisible()
  await expectSound(page)
  expect(await status(page)).toBe(401)
  await page.getByRole('link', { name: 'Logg inn' }).click()
  await expect(page.locator('#login')).toBeVisible()
})

test('turns away who is not invited', async ({ page }) => {
  await page.goto('/')
  await fillSignIn(page, 'nico')
  await expect(page.getByRole('heading', { name: 'Ingen tilgang' })).toBeVisible()
  await expect(page.getByText('Bare de som er invitert')).toBeVisible()
  await expectSound(page)
  expect(await status(page)).toBe(401)
  await page.getByRole('link', { name: 'Bruk en annen konto' }).click()
  await fillSignIn(page, 'ada')
  await expect(banner(page).getByText('Ada Admin')).toBeVisible()
})

test('asks which provider to sign in with, where there are more', async ({ page }) => {
  const providers = ['oidc', 'google', 'microsoft', 'github']
  await page.route('/auth/providers', (route) =>
    route.fulfill({ json: providers.map((id) => ({ id, name: null })) }),
  )
  await page.goto('/sign-in?return_to=%2Fpeople&switch=true')
  await expect(page).toHaveTitle('Logg inn - Kvittert')
  await expect(page.getByRole('link')).toHaveText([
    'Logg inn med organisasjonskonto',
    'Logg inn med Google',
    'Logg inn med Microsoft',
    'Logg inn med GitHub',
  ])
  await expect(page.getByRole('link', { name: 'GitHub' })).toHaveAttribute(
    'href',
    '/auth/login?return_to=%2Fpeople&switch=true&provider=github',
  )
  await expectSound(page)
})

test('tells when the server fails, rather than showing nothing', async ({ page }) => {
  await page.route('/api/me', (route) => route.fulfill({ status: 500 }))
  await page.goto('/')
  await expect(page.getByRole('heading', { name: 'Ingen kontakt' })).toBeVisible()
  await expectSound(page)
  await page.unroute('/api/me')
  await page.getByRole('link', { name: 'Prøv igjen' }).click()
  await expect(page.locator('#login')).toBeVisible()
})

test('has its logo as the icon of the page', async ({ page }) => {
  await page.goto('/signed-out')
  const icons = await page
    .locator('link[rel="icon"], link[rel="apple-touch-icon"]')
    .evaluateAll((links) => links.map((link) => (link as HTMLLinkElement).href))
  expect(icons).toHaveLength(3)
  for (const icon of icons) {
    const answer = await page.request.get(icon)
    expect(answer.ok()).toBe(true)
    expect(answer.headers()['content-type']).toMatch(/^image\//)
  }
})
