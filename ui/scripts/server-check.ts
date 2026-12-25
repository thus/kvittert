// Uses the application of deploy/server as people do, in a browser, for scripts/server-test:
//
//   make NAME    signs in, makes the organization NAME, and tells the link of an invitation
//   saw NAME     signs in, and tells whether that is the organization one has access to
//   join LINK    opens the link of an invitation, and signs in to accept it
//   administers LINK  as join, and sees the page of who has access, as an administrator does
//   turned-away  signs in, and is told that one has no access
//
// Who signs in is Ada, or SIGN_IN as the email, the password and the name, separated by tabs.
import { chromium, type Page } from '@playwright/test'

const app = process.env.KVITTERT_URL ?? ''
const [task, given = ''] = process.argv.slice(2)
const [email = '', password = '', name = ''] = (
  process.env.SIGN_IN ?? 'ada@example.test\tpassword\tAda Admin'
).split('\t')

function check(holds: boolean, what: string) {
  if (!holds) throw new Error(`Not so: ${what}`)
}

/** Makes the organization and an invitation to it, whose link is told. */
async function make(page: Page) {
  await page.getByLabel('Navn på organisasjonen').fill(given)
  await page.getByRole('button', { name: 'Opprett' }).click()
  await page.getByRole('button', { name: 'Inviter', exact: true }).click()
  await page.getByLabel('Hvem er den til?').fill('Dora')
  await page.getByRole('checkbox', { name: 'Kasserer' }).check()
  await page.getByRole('button', { name: 'Lag lenke' }).click()
  const link = await page.getByLabel('Lenke', { exact: true }).inputValue()
  check(link.startsWith(`${app}/invite/`), `${link} is of ${app}`)
  console.log(`Made "${given}", and an invitation: ${link}`)
}

const browser = await chromium.launch()
try {
  const context = await browser.newContext({ ignoreHTTPSErrors: true, locale: 'nb-NO' })
  context.setDefaultTimeout(15_000)
  // Which the console may not tell of, as of a page that is left at once.
  await context.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (event) => {
      sessionStorage.setItem(
        'violations',
        `${sessionStorage.getItem('violations') ?? ''}${event.effectiveDirective} ${event.blockedURI}; `,
      )
    })
  })
  const page = await context.newPage()
  // On the provider's pages, such as what their security headers forbid. Not the application's
  // own, which asks who is signed in before anyone is.
  const errors: string[] = []
  page.on('console', (message) => {
    const { url } = message.location()
    const provider = url.startsWith(`${app}/dex/`) || !url.startsWith(`${app}/`)
    if (message.type() === 'error' && provider) errors.push(`${message.text()} (${url})`)
  })
  const invited = task === 'join' || task === 'administers'
  await page.goto(invited ? given : app)
  if (invited) await page.getByRole('link', { name: /^Logg inn med/ }).click()
  await page.locator('#login').fill(email)
  await page.locator('#password').fill(password)
  await page.waitForLoadState('load')
  const violations = await page.evaluate(() => sessionStorage.getItem('violations'))
  check(violations === null, `the sign-in page breaks no CSP: ${violations ?? ''}`)
  await page.locator('#submit-login').click()
  if (task === 'turned-away') {
    await page.getByRole('heading', { name: 'Ingen tilgang' }).waitFor()
    console.log(`${name} signed in, and has no access.`)
  } else {
    await page.getByRole('banner').getByText(name, { exact: true }).waitFor()
    const cookies = await context.cookies()
    const session = cookies.find(({ name }) => name.endsWith('kvittert_session'))
    check(session?.secure === true, 'the session is kept to HTTPS')
    if (task === 'make') await make(page)
    else if (task === 'saw') {
      await page.getByRole('heading', { level: 1, name: given, exact: true }).waitFor()
      console.log(`${name} has access to "${given}".`)
    } else {
      await page.getByRole('link', { name: 'Oppsett', exact: true }).waitFor()
      if (task === 'administers') {
        await page.getByRole('link', { name: 'Personer', exact: true }).click()
        await page.getByText('Brukte en administratorlenke fra den som driver løsningen').waitFor()
      }
      console.log(`${name} came in by the link.`)
    }
  }
  check(errors.length === 0, `no errors in the console: ${errors.join('; ')}`)
} finally {
  await browser.close()
}
