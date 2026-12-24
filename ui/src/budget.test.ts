import { expect, it } from 'vitest'

import { budgetYears, cameOf, carryOver, groupsOf, leftOf, newRow, readGroups } from './budget'
import { books } from './testing'

const lines = [
  { category: 'food', activity: null, amount: 100 },
  { category: 'food', activity: 'club', amount: 500 },
  { category: 'sales', activity: 'club', amount: 900 },
]

it('is written by activity, and read as it was', () => {
  const groups = groupsOf(books, lines)
  expect(
    groups.map(({ activity, rows }) => [activity, ...rows.map((row) => row.category)]),
  ).toEqual([
    ['club', 'sales', 'food'],
    ['', 'food'],
  ])
  const read = readGroups(groups)
  expect(read.faults.size).toBe(0)
  expect(new Set(read.lines)).toEqual(new Set(lines))
  expect(leftOf(books, read.lines)).toBe(300)
  // There is always somewhere to begin.
  expect(groupsOf(books, [])).toEqual([{ activity: '', rows: [] }])
})

it('tells what is wrong with a line, but not with one that is empty', () => {
  const rows = [
    newRow(),
    newRow('food', '5'),
    newRow('food', '6'),
    newRow('', '7'),
    newRow('sales', '0'),
  ]
  const { lines: read, faults } = readGroups([{ activity: '', rows }])
  expect(read).toEqual([{ category: 'food', activity: null, amount: 500 }])
  expect(rows.map(({ key }) => faults.get(key))).toEqual([
    undefined,
    undefined,
    'twice',
    'category',
    'amount',
  ])
})

it('plans by what came of a year, but for what went the wrong way', () => {
  const activities = [
    { activity: 'club', category: 'food', amount: -300 },
    { activity: null, category: 'food', amount: 20 },
    { activity: null, category: 'sales', amount: 900 },
  ]
  const report = { from: '', to: '', categories: [], accounts: [], activities, budget: [] }
  expect(cameOf(books, report)).toEqual([
    { activity: 'club', category: 'food', amount: 300 },
    { activity: null, category: 'sales', amount: 900 },
  ])
})

it('can be of the next year', () => {
  expect(budgetYears(books)).toEqual([2027, 2026])
})

it('plans for the activities of the year, and tells what it leaves out', () => {
  const party = (id: string, name: string, day: string) => ({
    ...{ id, name, day },
    ...{ closed: false, used: true },
  })
  const now = {
    ...books,
    activities: [
      ...books.activities,
      party('then', 'Sommerfest', '2026-06-17'),
      party('now', 'Sommerfest', '2027-06-16'),
      party('trip', 'Tur', '2026-05-01'),
    ],
  }
  const food = (activity: string | null, amount: number) => ({ category: 'food', activity, amount })
  const old = [
    food('then', 100),
    food('now', 5),
    food('trip', 200),
    food('club', 300),
    food(null, 4),
  ]
  const { lines: carried, without } = carryOver(now, old, 2026)
  expect(carried).toEqual([food('now', 105), food('club', 300), food(null, 4)])
  expect(without.map(({ name }) => name)).toEqual(['Tur'])
  const closed = { ...now, categories: now.categories.map((each) => ({ ...each, closed: true })) }
  const none = carryOver(closed, [food(null, 4), food('club', 3)], 2026)
  expect(none.lines).toEqual([])
  expect(none.without.map(({ name }) => name)).toEqual(['Mat'])
})
