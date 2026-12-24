// What is planned for a year, as it is written and sent (server/src/api/budget.rs). Reports tell of it
// beside what came of it.
import { yearOf, years, type Activity, type Books } from './books'
import { parseAmount, writeAmount } from './money'
import type { Report } from './reports'

/** An amount of a category, for an activity or for none: more than nothing, whichever way it goes. */
export interface Planned {
  category: string
  activity: string | null
  amount: number
}

/** Those that can have a budget: the next one too, for it to be there as the year begins. */
export function budgetYears(books: Books): number[] {
  const all = years(books)
  return [(all[0] ?? 0) + 1, ...all]
}

export const plannedIn = ({ budget }: Report): Planned[] =>
  budget.map((line) => ({ ...line, amount: Math.abs(line.amount) }))

/** What came of a year, to plan another by, but for what went the wrong way, as money given back. */
export const cameOf = (books: Books, { activities }: Report): Planned[] =>
  activities.flatMap((line) => {
    const kind = books.categories.find(({ id }) => id === line.category)?.kind
    const amount = kind === 'income' ? line.amount : -line.amount
    return amount > 0 ? [{ ...line, amount }] : []
  })

/**
 * `lines` of another year, to plan `year` by: for an activity that was then, those of the one with its
 * name that is now. Without one they are left out, as is what is no longer in use, and `without` tells
 * of which.
 */
export function carryOver(
  books: Books,
  lines: Planned[],
  year: number,
): { lines: Planned[]; without: (Activity | { name: string; day: null })[] } {
  const goesOn = ({ day, closed }: Activity) =>
    !closed && (day === null || yearOf(books, day) === year)
  const without = new Map<string, Activity | { name: string; day: null }>()
  const sums = new Map<string, Planned>()
  for (const { category: categoryId, activity: activityId, amount } of lines) {
    const category = books.categories.find(({ id }) => id === categoryId)
    const then = books.activities.find(({ id }) => id === activityId)
    if (!category || (activityId !== null && !then)) continue
    const now =
      then &&
      (goesOn(then) ? then : books.activities.find((a) => goesOn(a) && a.name === then.name))
    if (then && !now) without.set(then.id, then)
    else if (category.closed) without.set(categoryId, { name: category.name, day: null })
    else {
      const key = `${categoryId} ${now?.id ?? ''}`
      const sum = (sums.get(key)?.amount ?? 0) + amount
      sums.set(key, { category: categoryId, activity: now?.id ?? null, amount: sum })
    }
  }
  return { lines: [...sums.values()], without: [...without.values()] }
}

export interface Row {
  key: number
  category: string
  amount: string
}
/** What is planned for an activity, or for none if it is empty. */
export interface Group {
  activity: string
  rows: Row[]
}

let keys = 0
export const newRow = (category = '', amount = ''): Row => ({ key: ++keys, category, amount })

/** `lines` as they are written: by activity in the order of `books`, and last what is for none. */
export function groupsOf(books: Books, lines: Planned[]): Group[] {
  const place = (id: string) => books.categories.findIndex((each) => each.id === id)
  const rowsOf = (activity: string | null) =>
    lines
      .filter((line) => line.activity === activity)
      .sort((a, b) => place(a.category) - place(b.category))
      .map(({ category, amount }) => newRow(category, writeAmount(amount)))
  return [
    ...books.activities
      .map(({ id }) => ({ activity: id, rows: rowsOf(id) }))
      .filter(({ rows }) => rows.length > 0),
    { activity: '', rows: rowsOf(null) },
  ]
}

export type Fault = 'amount' | 'category' | 'twice'
const isEmpty = ({ category, amount }: Row) => !category && !amount.trim()

/** What `groups` plan, and what is wrong with a row, by its key. One with nothing in it is none. */
export function readGroups(groups: Group[]): { lines: Planned[]; faults: Map<number, Fault> } {
  const lines: Planned[] = []
  const faults = new Map<number, Fault>()
  for (const { activity, rows } of groups) {
    const seen = new Set<string>()
    for (const row of rows) {
      if (isEmpty(row)) continue
      const amount = parseAmount(row.amount)
      if (!row.category) faults.set(row.key, 'category')
      else if (seen.has(row.category)) faults.set(row.key, 'twice')
      else if (!amount) faults.set(row.key, 'amount')
      else lines.push({ category: row.category, activity: activity || null, amount })
      seen.add(row.category)
    }
  }
  return { lines, faults }
}

/** What `lines` leave, or lack. */
export const leftOf = (books: Books, lines: Planned[]): number =>
  lines.reduce((sum, { category, amount }) => {
    const kind = books.categories.find(({ id }) => id === category)?.kind
    return kind === 'income' ? sum + amount : sum - amount
  }, 0)
