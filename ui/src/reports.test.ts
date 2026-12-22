import { expect, it } from 'vitest'

import {
  activitiesOf,
  balanceOf,
  csv,
  ledgersOf,
  postingRows,
  resultOf,
  type Report,
} from './reports'
import { books, entry } from './testing'

const report: Report = {
  from: '2026-08-01',
  to: '2027-07-31',
  categories: [
    { category: 'sales', amount: 900, before: 0 },
    { category: 'food', amount: -300, before: -50 },
  ],
  accounts: [
    { account: 'bank', opening: 1_000, closing: 1_800 },
    { account: 'vipps', opening: 0, closing: 0 },
    { account: 'owed', opening: -50, closing: -250 },
  ],
  activities: [
    { activity: null, category: 'sales', amount: 900 },
    { activity: 'club', category: 'food', amount: -300 },
  ],
}

it('has a result that is what equity grew by', () => {
  const result = resultOf(books, report)
  expect([result.income.amount, result.expense.amount, result.amount]).toEqual([900, -300, 600])
  expect(result.before).toBe(-50)
  const { assets, debt, equity } = balanceOf(books, report)
  expect([assets.closing, debt.closing]).toEqual([1_800, 250])
  expect(equity.closing - equity.opening).toBe(result.amount)
})

it('has what is of no activity last', () => {
  const activities = activitiesOf(books, report)
  expect(activities.map(({ name, income, expenses }) => [name, income, expenses])).toEqual([
    ['Fredagsklubb', 0, -300],
    ['', 900, 0],
  ])
})

it('has the balance after each posting', () => {
  const entries = [
    { ...entry(2, 'income', 900), day: '2026-10-10' },
    entry(3, 'outlay', -200),
    entry(1, 'expense', -100),
  ]
  const ledgers = ledgersOf(books, report, entries)
  const told = ledgers.map(({ of, rows }) => [of.number, ...rows.map(({ balance }) => balance)])
  expect(told).toEqual([
    [1920, 900, 1_800],
    [2910, -250],
    [3010, -900],
    [4010, 100, 300],
  ])
})

it('is written for spreadsheets, with no formulas', () => {
  const odd = { ...entry(1, 'expense', -123_450), description: '=1+1; "a"', party: '-' }
  const [head, first] = csv(postingRows(books, [odd], ['ID'])).split('\r\n')
  expect(head).toBe('\ufeffID')
  expect(first).toBe(`FAU-1;2026-10-09;"'=1+1; ""a""";'-;1920 Brukskonto;;;1234,50`)
  expect(csv([[-50, -0]])).toBe('\ufeff-0,50;0,00\r\n')
})
