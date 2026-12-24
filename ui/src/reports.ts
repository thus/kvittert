// The accounts of a year, from what the server sums up (server/src/api/reports.rs) and the entries.
import {
  idOf,
  nameIn,
  numbered,
  type Account,
  type Books,
  type Category,
  type Entry,
} from './books'
import { writeAmount } from './money'

export interface Report {
  from: string
  to: string
  /** What came in is more than nothing, and what went out less. */
  categories: { category: string; amount: number; before: number }[]
  accounts: { account: string; opening: number; closing: number }[]
  activities: { activity: string | null; category: string; amount: number }[]
  /** What was planned, in the same way, if anything was. */
  budget: { activity: string | null; category: string; amount: number }[]
}

/** Whether the year is over, so that all of it is there. */
export const isOver = (books: Books, { to }: Report) => to < books.today
/** Whether there are accounts of the year before. */
export const hasBefore = (books: Books, { from }: Report) => from > books.begins

export interface Sums {
  amount: number
  before: number
}
/** With what was planned: what is not is no part of it. */
interface Planned {
  budget: number | null
}
export interface Part extends Sums, Planned {
  rows: (Sums & { category: Category; budget: number | null })[]
}
const none = (): Part => ({ rows: [], amount: 0, before: 0, budget: null })
/** What `lines` come to, or nothing at all without any. */
const sumOf = (lines: { amount: number }[]): number | null =>
  lines.length === 0 ? null : lines.reduce((sum, { amount }) => sum + amount, 0)

/** What two plans come to, of which either may be none. */
const plus = (a: number | null, b: number | null) => (a === null ? b : a + (b ?? 0))

/** What came in and went out, by category, this year and the last. */
export function resultOf(
  books: Books,
  report: Report,
): { income: Part; expense: Part } & Sums & Planned {
  const parts = { income: none(), expense: none() }
  for (const category of [...books.categories].sort((a, b) => a.number - b.number)) {
    const of = report.categories.find((each) => each.category === category.id)
    const { amount, before } = of ?? { amount: 0, before: 0 }
    const budget = sumOf(report.budget.filter((each) => each.category === category.id))
    if (amount === 0 && before === 0 && budget === null) continue
    const part = parts[category.kind]
    part.rows.push({ category, amount, before, budget })
    part.amount += amount
    part.before += before
    part.budget = plus(part.budget, budget)
  }
  return {
    ...parts,
    amount: parts.income.amount + parts.expense.amount,
    before: parts.income.before + parts.expense.before,
    budget: plus(parts.income.budget, parts.expense.budget),
  }
}

export interface Balance {
  rows: { account: Account; opening: number; closing: number }[]
  opening: number
  closing: number
}

/** What there is, what is owed of it, as more than nothing, and what is then left. */
export function balanceOf(books: Books, report: Report) {
  const side = (owed: boolean): Balance => {
    const rows = report.accounts.flatMap(({ account: id, opening, closing }) => {
      const account = books.accounts.find((each) => each.id === id)
      if (!account || (account.kind === 'owed') !== owed) return []
      if (account.closed && opening === 0 && closing === 0) return []
      return [{ account, opening: owed ? -opening : opening, closing: owed ? -closing : closing }]
    })
    const sum = (of: 'opening' | 'closing') => rows.reduce((total, row) => total + row[of], 0)
    return { rows, opening: sum('opening'), closing: sum('closing') }
  }
  const [assets, debt] = [side(false), side(true)]
  return {
    assets,
    debt,
    equity: { opening: assets.opening - debt.opening, closing: assets.closing - debt.closing },
  }
}

export interface OfActivity {
  /** Of none if it is empty. */
  id: string
  name: string
  rows: { category: Category; amount: number; budget: number | null }[]
  income: number
  expenses: number
  /** What was planned to be left of it, if anything was planned for it. */
  budget: number | null
}

/** What each activity came to and was planned to, by name, and last what is of none. */
export function activitiesOf(books: Books, report: Report): OfActivity[] {
  const found = new Map<string, OfActivity>()
  const categories = [...books.categories].sort((a, b) => a.number - b.number)
  for (const activity of new Set(
    [...report.activities, ...report.budget].map((each) => each.activity),
  )) {
    const rows = categories.flatMap((category) => {
      const isIt = (each: Report['activities'][number]) =>
        each.activity === activity && each.category === category.id
      const amount = sumOf(report.activities.filter(isIt)) ?? 0
      const budget = sumOf(report.budget.filter(isIt))
      return amount === 0 && budget === null ? [] : [{ category, amount, budget }]
    })
    if (rows.length === 0) continue
    const came = (kind: Category['kind']) =>
      sumOf(rows.filter(({ category }) => category.kind === kind)) ?? 0
    found.set(activity ?? '', {
      id: activity ?? '',
      name: nameIn(books.activities, activity),
      rows,
      income: came('income'),
      expenses: came('expense'),
      budget: sumOf(rows.flatMap(({ budget }) => (budget === null ? [] : [{ amount: budget }]))),
    })
  }
  return [...found.values()].sort(
    (a, b) => Number(a.id === '') - Number(b.id === '') || a.name.localeCompare(b.name, 'nb'),
  )
}

/** Whether `report` sums up `entries`, those of its year, rather than others recorded meanwhile. */
export function agree(report: Report, entries: Entry[]): boolean {
  const left = new Map<string, number>()
  const add = (id: string, amount: number) => left.set(id, (left.get(id) ?? 0) + amount)
  for (const { account, opening, closing } of report.accounts) add(account, closing - opening)
  // Which are the other way there.
  for (const { category, amount } of report.categories) add(category, -amount)
  for (const { account, category, amount } of entries.flatMap(({ postings }) => postings)) {
    add(account ?? category ?? '', -amount)
  }
  return [...left.values()].every((amount) => amount === 0)
}

export interface LedgerRow {
  entry: Entry
  activity: string
  amount: number
  /** After it. */
  balance: number
}
export interface Ledger {
  /** The account or category. */
  of: Account | Category
  /** As the year begins: nothing for a category. */
  opening: number
  closing: number
  rows: LedgerRow[]
}

/** In the order they happened. */
export const inOrder = (entries: Entry[]) =>
  [...entries].sort((a, b) => a.day.localeCompare(b.day) || a.number - b.number)

/** All that is posted in `entries`, those of the year, by account and category. */
export function ledgersOf(books: Books, report: Report, entries: Entry[]): Ledger[] {
  const ledgers = new Map<string, Ledger>()
  for (const of of [...books.accounts, ...books.categories]) {
    const opening = report.accounts.find(({ account }) => account === of.id)?.opening ?? 0
    ledgers.set(of.id, { of, opening, closing: opening, rows: [] })
  }
  for (const entry of inOrder(entries)) {
    for (const { account, category, activity, amount } of entry.postings) {
      const ledger = ledgers.get(account ?? category ?? '')
      if (!ledger) continue
      ledger.closing += amount
      const name = nameIn(books.activities, activity)
      ledger.rows.push({ entry, activity: name, amount, balance: ledger.closing })
    }
  }
  return [...ledgers.values()]
    .filter(({ rows, opening }) => rows.length > 0 || opening !== 0)
    .sort((a, b) => a.of.number - b.of.number)
}

/** What a posting is of, as "1920 Brukskonto". */
export function postedTo(
  books: Books,
  { account, category }: { account: string | null; category: string | null },
): string {
  const all: { id: string; number: number; name: string }[] = [
    ...books.accounts,
    ...books.categories,
  ]
  const of = all.find(({ id }) => id === (account ?? category))
  return of ? numbered(of) : ''
}

export type Cell = string | number
/** An amount as spreadsheets read it. */
const written = (amount: number) => writeAmount(amount).replace('−', '-')

/** All postings of `entries`, for a spreadsheet, below `head`. */
export const postingRows = (books: Books, entries: Entry[], head: string[]): Cell[][] => [
  head,
  ...[...entries]
    .sort((a, b) => a.number - b.number)
    .flatMap((entry) =>
      entry.postings.map((posting) => [
        idOf(books, entry),
        entry.day,
        entry.description,
        entry.party ?? '',
        postedTo(books, posting),
        nameIn(books.activities, posting.activity),
        posting.amount > 0 ? posting.amount : '',
        posting.amount < 0 ? -posting.amount : '',
      ]),
    ),
]

/** `rows` as a CSV file, where numbers are amounts. Text is never a formula, whoever wrote it. */
export function csv(rows: Cell[][]): string {
  const cell = (value: Cell) => {
    if (typeof value === 'number') return written(value)
    const text = /^[=+\-@\t\r]/.test(value) ? `'${value}` : value
    return /[";\n\r]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text
  }
  // With the mark that Excel knows UTF-8 by.
  return `\ufeff${rows.map((row) => row.map(cell).join(';')).join('\r\n')}\r\n`
}

/** `text` as the name of a file, on any system: some take 255 bytes, and Windows none of these. */
export const fileName = (text: string) =>
  Array.from(text.replace(/[<>:"/\\|?*\p{Cc}]/gu, '-'))
    .slice(0, 60)
    .join('')
    .replace(/[. ]+$/, '')

const ENDINGS: Record<string, string> = {
  'application/pdf': 'pdf',
  'image/jpeg': 'jpg',
  'image/png': 'png',
  'image/webp': 'webp',
}

/** The receipts of `entries`, each with a name by its entry, as "FAU-142 Pizza (2).pdf". */
export const receiptFiles = (books: Books, entries: Entry[]) =>
  [...entries]
    .sort((a, b) => a.number - b.number)
    .flatMap((entry) =>
      entry.receipts.map(({ id, mediaType, size }, at) => {
        const name = fileName(`${idOf(books, entry)} ${entry.description}`)
        const nth = at === 0 ? '' : ` (${String(at + 1)})`
        return { id, size, name: `${name}${nth}.${ENDINGS[mediaType] ?? 'bin'}` }
      }),
    )

export function download(name: string, content: Blob): void {
  const url = URL.createObjectURL(content)
  const link = document.createElement('a')
  link.href = url
  link.download = name
  link.click()
  // Not at once: some browsers have only begun to read it.
  setTimeout(() => {
    URL.revokeObjectURL(url)
  }, 60_000)
}
