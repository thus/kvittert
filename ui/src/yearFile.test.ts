import { expect, it } from 'vitest'

import type { Report } from './reports'
import { books } from './testing'
import { sheetOf, yearFileName } from './yearFile'

it('has the year in the name of a file, however long the rest is', () => {
  expect(yearFileName('FAU Solbakken', '2026/27', 'zip')).toBe('FAU Solbakken 2026-27.zip')
  expect(yearFileName('F'.repeat(100), '2026/27', 'zip')).toMatch(/^F{60} 2026-27\.zip$/)
})

it('has the budget in the sheet of a year only if there is one', async () => {
  const report: Report = {
    from: '2026-08-01',
    to: '2027-07-31',
    categories: [
      { category: 'sales', amount: 900, before: 0 },
      { category: 'food', amount: -300, before: 0 },
    ],
    accounts: [],
    activities: [{ activity: null, category: 'food', amount: -300 }],
    budget: [],
  }
  const rowsOf = async (of: Report) => {
    const { content } = sheetOf('accounts', { books, year: 2026, report: of, entries: [] })
    return (await content.text()).split('\r\n')
  }
  expect((await rowsOf(report))[0]).toMatch(/Resultatregnskap;;2026\/27$/)
  const planned = await rowsOf({
    ...report,
    budget: [{ activity: null, category: 'food', amount: -200 }],
  })
  expect(planned[0]).toMatch(/;2026\/27;Budsjett;Avvik$/)
  expect(planned).toContain('3010;Kiosk;9,00;;')
  expect(planned).toContain('4010;Mat;-3,00;-2,00;-1,00')
  expect(planned).toContain(';Årets resultat;6,00;-2,00;8,00')
})
