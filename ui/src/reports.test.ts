import { expect, it } from 'vitest'

import {
  activitiesOf,
  agree,
  balanceOf,
  csv,
  ledgersOf,
  postingRows,
  receiptFiles,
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
  budget: [],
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

it('names receipts by their entry, as any system takes it', () => {
  const receipt = { id: 'a', name: 'IMG_1.jpg', mediaType: 'image/jpeg', size: 1 }
  const several = [receipt, { ...receipt, id: 'b', mediaType: 'application/pdf' }]
  const entries = [
    { ...entry(12, 'expense', -100), description: 'Brus/is: "stor" 😀', receipts: several },
    { ...entry(2, 'outlay', -100), description: 'ø'.repeat(200), receipts: [receipt] },
    entry(3, 'income', 100),
  ]
  expect(receiptFiles(books, entries)).toEqual([
    { id: 'a', size: 1, name: `FAU-2 ${'ø'.repeat(54)}.jpg` },
    { id: 'a', size: 1, name: 'FAU-12 Brus-is- -stor- 😀.jpg' },
    { id: 'b', size: 1, name: 'FAU-12 Brus-is- -stor- 😀 (2).pdf' },
  ])
})

it('tells whether the sums are of the entries', () => {
  const entries = [entry(1, 'expense', -100), entry(2, 'income', 900)]
  const summed: Report = {
    ...report,
    categories: [
      { category: 'sales', amount: 900, before: 5 },
      { category: 'food', amount: -100, before: 0 },
    ],
    accounts: [{ account: 'bank', opening: 1_000, closing: 1_800 }],
  }
  expect(agree(summed, entries)).toBe(true)
  expect(agree(summed, [...entries, entry(3, 'outlay', -50)])).toBe(false)
  expect(agree(summed, entries.slice(1))).toBe(false)
})

it('has what was planned beside what came, also where only one of them is', () => {
  const budget = [
    { activity: null, category: 'food', amount: -100 },
    { activity: 'club', category: 'food', amount: -500 },
  ]
  const result = resultOf(books, { ...report, budget })
  expect(result.income.rows.map((row) => row.budget)).toEqual([null])
  expect(result.expense.rows.map((row) => row.budget)).toEqual([-600])
  // None is not a budget of nothing.
  expect([result.income.budget, result.expense.budget, result.budget]).toEqual([null, -600, -600])
  const told = activitiesOf(books, { ...report, budget }).map(({ name, rows, budget }) => [
    name,
    budget,
    ...rows.map((row) => [row.amount, row.budget]),
  ])
  expect(told).toEqual([
    ['Fredagsklubb', -500, [-300, -500]],
    ['', -100, [900, null], [0, -100]],
  ])
})
