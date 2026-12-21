import { expect, test } from '@playwright/test'

import { banner, elsewhere, expectSound, fillSignIn, group, invite } from './pages.ts'

// Each of a person of its own, whom an earlier run on the same stack may have left a member.
test.beforeEach(async ({ page }, { title }) => {
  const name = title.includes('Kari') ? 'Kari Kasserer' : title.includes('Liv') ? 'Liv Leaving' : ''
  const me = (await (await page.request.get('/api/me')).json()) as {
    organizations: { id: string }[]
  }
  const path = `/api/organizations/${me.organizations[0]?.id ?? ''}`
  const people = (await (await page.request.get(`${path}/people`)).json()) as {
    members: { id: string; name: string }[]
  }
  for (const { id } of people.members.filter((each) => each.name === name)) {
    const headers = { 'x-ledger-request': '1' }
    await page.request.delete(`${path}/members/${id}`, { headers })
  }
})

test('makes a link to send, and copies it', async ({ page }) => {
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write'])
  await page.goto('/')
  await banner(page).getByRole('link', { name: 'Personer' }).click()
  await page.getByRole('button', { name: 'Inviter', exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Inviter en person' })
  const name = dialog.getByLabel('Hvem er den til?')
  await expect(name).toBeFocused()
  await dialog.getByRole('button', { name: 'Lag lenke' }).click()
  await expect(name).toBeFocused()
  await expect(name).toHaveAccessibleDescription(/^Fyll ut navnet\./)
  await expectSound(page)
  await name.fill('Per fra 4A')
  await dialog.getByRole('checkbox', { name: 'Kasserer' }).check()
  await dialog.getByRole('button', { name: 'Lag lenke' }).click()

  const made = page.getByRole('dialog', { name: 'Lenke til Per fra 4A' })
  await expect(made.getByLabel('Lenke', { exact: true })).toBeFocused()
  await made.getByRole('button', { name: 'Kopier' }).click()
  await expect(made.getByRole('status')).toHaveText('Kopiert.')
  await expectSound(page)
  const link = await page.evaluate(() => navigator.clipboard.readText())
  expect(link).toMatch(/\/invite\/[\w-]{43}$/)
  await made.getByRole('button', { name: 'Lukk' }).click()
  await expect(page.getByRole('button', { name: 'Inviter', exact: true })).toBeFocused()
  const invitation = group(page, /^Ubrukte/).getByRole('listitem')
  await expect(invitation.filter({ hasText: 'Per fra 4A' })).toContainText('Laget av Ada Admin')
  await page.getByRole('button', { name: 'Trekk tilbake invitasjonen til Per fra 4A' }).click()
  await expect(page.getByRole('status')).toContainText('Per fra 4A')
})

test('lets Kari in, who then keeps the accounts but not the people', async ({ page, browser }) => {
  const link = await invite(page, 'Kari fra 3B', ['Kasserer'])
  // Kari opens it, and signs in.
  const kari = await elsewhere(browser)
  await kari.goto(link)
  await expect(kari.getByRole('heading', { name: 'Bli med i FAU Solbakken' })).toBeVisible()
  await expect(kari.getByText('Kari fra 3B')).toBeVisible()
  await expect(kari.getByText('Kasserer', { exact: true })).toBeVisible()
  await expectSound(kari)
  await kari.getByRole('link', { name: 'Logg inn med organisasjonskonto' }).click()
  await fillSignIn(kari, 'kari')
  await expect(kari).toHaveURL('/')
  await expect(kari.getByRole('heading', { level: 1, name: 'FAU Solbakken' })).toBeVisible()
  await expect(banner(kari).getByRole('link', { name: 'Personer' })).toHaveCount(0)
  await kari.goto('/people')
  await expect(kari.getByRole('heading', { name: 'Finnes ikke' })).toBeVisible()

  // The link is spent, for Kari and anyone else.
  await kari.goto(link)
  await expect(
    kari.getByRole('heading', { name: 'Invitasjonen gjelder ikke lenger' }),
  ).toBeVisible()
  await expectSound(kari)

  await page.reload()
  const member = group(page, /^Har tilgang/).getByRole('listitem')
  await expect(member.filter({ hasText: 'Kari Kasserer' })).toContainText(
    /Invitert som Kari fra 3B/,
  )
  await expect(member.filter({ hasText: 'Ada Admin' })).toContainText('(deg)')
  await expectSound(page)
})

test('changes what Liv may do, and removes her access', async ({ page, browser }) => {
  const link = await invite(page, 'Liv Leaving', [])
  const liv = await elsewhere(browser)
  await liv.goto(link)
  await liv.getByRole('link', { name: 'Logg inn med organisasjonskonto' }).click()
  await fillSignIn(liv, 'liv')
  await expect(banner(liv).getByText('Liv Leaving')).toBeVisible()

  await page.reload()
  const row = group(page, /^Har tilgang/)
    .getByRole('listitem')
    .filter({ hasText: 'Liv Leaving' })
  await expect(row).toContainText('Kan se')
  const change = row.getByRole('button', { name: 'Endre tilgangen til Liv Leaving' })
  await change.click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('checkbox', { name: 'Administrator' }).check()
  await expectSound(page)
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(page.getByRole('status')).toHaveText('Tilgangen til Liv Leaving er endret.')
  await expect(row).toContainText('Administrator')
  await expect(change).toBeFocused()
  await liv.reload()
  await expect(banner(liv).getByRole('link', { name: 'Personer' })).toBeVisible()

  await change.click()
  await dialog.getByRole('button', { name: 'Fjern tilgang' }).click()
  await expect(dialog.getByRole('button', { name: 'Avbryt' })).toBeFocused()
  await expectSound(page)
  await dialog.getByRole('button', { name: 'Fjern tilgang' }).click()
  await expect(page.getByRole('status')).toHaveText('Liv Leaving har ikke lenger tilgang.')
  await expect(row).toHaveCount(0)
  // Out at once, and turned away as she signs in again.
  await liv.reload()
  await fillSignIn(liv, 'liv')
  await expect(liv.getByRole('heading', { name: 'Ingen tilgang' })).toBeVisible()
})

test('withdraws an invitation, whose link is then of no use', async ({ page, browser }) => {
  const link = await invite(page, 'Nico Nobody', [])
  await page.getByRole('button', { name: 'Trekk tilbake invitasjonen til Nico Nobody' }).click()
  await expect(page.getByRole('status')).toHaveText(
    'Invitasjonen til Nico Nobody er trukket tilbake.',
  )
  const nico = await elsewhere(browser)
  await nico.goto(link)
  await expect(nico.getByRole('heading', { name: /gjelder ikke lenger/ })).toBeVisible()
})

test('greets who is invited in the language of their browser', async ({ page, browser }) => {
  const link = await invite(page, 'Erin English', ['Kasserer'])
  const erin = await elsewhere(browser, 'en-GB')
  await erin.goto(link)
  await expect(erin.getByRole('heading', { name: 'Join FAU Solbakken' })).toBeVisible()
  await expect(erin.getByText('Treasurer')).toBeVisible()
  await page.getByRole('button', { name: 'Trekk tilbake invitasjonen til Erin English' }).click()
})

test('keeps a dialog open until what it does is done', async ({ page }) => {
  await page.goto('/people')
  await page.getByRole('button', { name: 'Inviter', exact: true }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByLabel('Hvem er den til?').fill('Sen Sending')
  let release = () => {}
  const held = new Promise<void>((resolve) => (release = resolve))
  await page.route('**/invitations', async (route) => {
    await held
    await route.continue()
  })
  await dialog.getByRole('button', { name: 'Lag lenke' }).click()
  // Twice, as browsers let nothing keep a dialog open the second time.
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await expect(dialog).toBeVisible()
  release()
  await expect(dialog.getByRole('heading', { name: 'Lenke til Sen Sending' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await page.getByRole('button', { name: 'Trekk tilbake invitasjonen til Sen Sending' }).click()
  await expect(page.getByRole('status')).toContainText('Sen Sending')
})

test('shows the latest as someone was removed meanwhile', async ({ page }) => {
  await page.goto('/people')
  await page.getByRole('button', { name: 'Endre tilgangen til Ada Admin' }).click()
  await page.route('**/members/*', (route) =>
    route.fulfill({ status: 404, json: { code: 'not_found' } }),
  )
  const dialog = page.getByRole('dialog')
  const reloaded = page.waitForResponse('**/people')
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await reloaded
  await expect(dialog.getByRole('alert')).toContainText('Det nyeste vises nå.')
})

test('starts anew as one changes what one may do', async ({ page }) => {
  await page.goto('/people')
  await page.getByRole('button', { name: 'Endre tilgangen til Ada Admin' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('checkbox', { name: 'Administrator' }).uncheck()
  await expect(dialog.getByText('Ubrukte invitasjoner de har laget')).toBeVisible()
  await expectSound(page)
  // Who else is an administrator depends on the other tests.
  await page.route('**/members/*', (route) => route.fulfill({ status: 204 }))
  await dialog.getByRole('button', { name: 'Lagre' }).click()
  await expect(page).toHaveURL('/')
  await expect(page.getByRole('heading', { level: 1, name: 'FAU Solbakken' })).toBeVisible()
})

test('makes the organization once, however often one asks', async ({ page }) => {
  await page.route('/api/me', async (route) => {
    const me = (await (await route.fetch()).json()) as object
    await route.fulfill({ json: { ...me, organizations: [] } })
  })
  let asked = 0
  await page.route('/api/organizations', (route) => {
    asked += 1
    return route.fulfill({ status: 201, json: { id: 'made' } })
  })
  // The page it leads to is slow to come.
  await page.route('/people', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 500))
    await route.continue()
  })
  await page.goto('/')
  await page.getByLabel('Navn på organisasjonen').fill('FAU')
  // By the page itself until it is left, as Playwright waits for the next before it does more.
  await page.evaluate(() => {
    const make = document.querySelector<HTMLButtonElement>('main button[type=submit]')
    setInterval(() => make?.click(), 20)
  })
  // What is made is not among those of `/api/me` above.
  await expect(page.getByRole('heading', { name: 'Finnes ikke' })).toBeVisible()
  expect(asked).toBe(1)
})

test('tells an operator from outside that there is an organization', async ({ page }) => {
  await page.route('/api/me', async (route) => {
    const me = (await (await route.fetch()).json()) as object
    await route.fulfill({ json: { ...me, organizations: [] } })
  })
  await page.goto('/')
  await page.getByLabel('Navn på organisasjonen').fill('En til')
  await page.getByRole('button', { name: 'Opprett' }).click()
  await expect(page.getByRole('alert')).toContainText('Det finnes allerede en organisasjon')
  await expectSound(page)
})
