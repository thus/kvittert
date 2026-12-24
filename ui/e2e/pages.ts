import { AxeBuilder } from '@axe-core/playwright'
import { expect, type Browser, type Locator, type Page } from '@playwright/test'

/** Signs in at Dex as one of deploy/test/dex.yaml, from its form on. */
export async function fillSignIn(page: Page, user: string) {
  await page.locator('#login').fill(`${user}@example.test`)
  await page.locator('#password').fill('password')
  await page.locator('#submit-login').click()
}

/** A page in a browser of its own, where nobody is signed in. */
export const elsewhere = async (browser: Browser, locale = 'nb-NO') =>
  (await browser.newContext({ storageState: undefined, locale })).newPage()

export const banner = (page: Page) => page.getByRole('banner')

/** Has no faults that axe finds, in light and dark, and fits a phone. */
export async function expectSound(page: Page) {
  const size = page.viewportSize()
  for (const colorScheme of ['dark', 'light'] as const) {
    await page.emulateMedia({ colorScheme })
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([])
  }
  await page.setViewportSize({ width: 360, height: 740 })
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360)
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([])
  if (size) await page.setViewportSize(size)
}

/** Those who have access, or the invitations, on the People page. */
export const group = (page: Page, name: RegExp) =>
  page.getByRole('region').filter({ has: page.getByRole('heading', { name }) })

/** As an administrator: invites `name` with `roles`, and gives the link. */
export async function invite(page: Page, name: string, roles: string[]): Promise<string> {
  await page.goto('/people')
  await page.getByRole('button', { name: 'Inviter', exact: true }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Hvem er den til?').fill(name)
  for (const role of roles) await dialog.getByRole('checkbox', { name: role }).check()
  await dialog.getByRole('button', { name: 'Lag lenke' }).click()
  await expect(dialog.getByRole('heading', { name: `Lenke til ${name}` })).toBeVisible()
  const link = await dialog.getByLabel('Lenke', { exact: true }).inputValue()
  await dialog.getByRole('button', { name: 'Lukk' }).click()
  return link
}

/** The page called `name`, by the menu. Of who is in one organization alone. */
export async function goTo(page: Page, name: string) {
  await page.goto('/')
  await banner(page).getByRole('link', { name, exact: true }).click()
  await expect(page.getByRole('heading', { level: 1, name })).toBeVisible()
}

/** Chooses what is called `name`, whatever its number is. */
export async function pick(field: Locator, name: string) {
  const option = field.locator('option', { hasText: name }).first()
  await field.selectOption(await option.getAttribute('value'))
}

/** A picture, for a receipt. */
export const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==',
  'base64',
)
