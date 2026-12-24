// What is saved of a year: each report for a spreadsheet, and all of it, with the receipts.
import { api, ApiError } from './api'
import { idOf, yearName, type Books, type Entry } from './books'
import {
  activitiesOf,
  agree,
  balanceOf,
  csv,
  fileName,
  hasBefore,
  isOver,
  ledgersOf,
  postingRows,
  receiptFiles,
  resultOf,
  type Cell,
  type Report,
} from './reports'
import { t } from './text'
import { MAX_BYTES, type Zipped } from './zip'

export const KINDS = ['accounts', 'ledger', 'journal'] as const
export type Kind = (typeof KINDS)[number]

export interface OfYear {
  books: Books
  year: number
  report: Report
  entries: Entry[]
}

/** The report `of` a year, as rows of a spreadsheet. */
function cells(of: Kind, { books: now, year, report, entries }: OfYear): Cell[][] {
  const { list, entry } = t
  if (of === 'journal') {
    const head = [list.id, list.day, list.text, t.report.party, t.report.account, list.activity]
    return postingRows(now, entries, [...head, entry.debit, entry.credit])
  }
  if (of === 'ledger') {
    const head = [t.setting.number, t.report.account, list.id, list.day, list.text, list.activity]
    return [
      [...head, entry.debit, entry.credit, t.report.balanceAfter],
      ...ledgersOf(now, report, entries).flatMap(({ of, opening, rows }): Cell[][] => [
        [String(of.number), of.name, '', report.from, t.report.opening, '', '', '', opening],
        ...rows.map(({ entry: each, activity, amount, balance }): Cell[] => [
          String(of.number),
          of.name,
          idOf(now, each),
          each.day,
          each.description,
          activity,
          amount > 0 ? amount : '',
          amount < 0 ? -amount : '',
          balance,
        ]),
      ]),
    ]
  }
  const result = resultOf(now, report)
  const { assets, debt, equity } = balanceOf(now, report)
  const texts = t.report
  const before = (last: Cell) => (hasBefore(now, report) ? [last] : [])
  const isPlanned = report.budget.length > 0
  const planned = (amount: number, budget: number | null): Cell[] => {
    if (!isPlanned) return []
    return budget === null ? ['', ''] : [budget, amount - budget]
  }
  const plan = (budget: number | null): Cell[] => (isPlanned ? [budget ?? ''] : [])
  return [
    [
      texts.result,
      '',
      yearName(now, year),
      ...(isPlanned ? [t.budget.name, t.budget.apart] : []),
      ...before(yearName(now, year - 1)),
    ],
    ...(['income', 'expense'] as const).flatMap((of): Cell[][] => [
      ...result[of].rows.map(({ category, amount, budget, before: last }): Cell[] => [
        String(category.number),
        category.name,
        amount,
        ...planned(amount, budget),
        ...before(last),
      ]),
      [
        '',
        of === 'income' ? texts.sumIncome : texts.sumExpense,
        result[of].amount,
        ...planned(result[of].amount, result[of].budget),
        ...before(result[of].before),
      ],
    ]),
    [
      '',
      texts.profit,
      result.amount,
      ...planned(result.amount, result.budget),
      ...before(result.before),
    ],
    [],
    [texts.balance, '', texts.start, isOver(now, report) ? texts.end : texts.now],
    ...[...assets.rows, ...debt.rows].map(({ account, opening, closing }): Cell[] => [
      String(account.number),
      account.name,
      opening,
      closing,
    ]),
    ['', texts.sumAssets, assets.opening, assets.closing],
    ['', texts.sumDebt, debt.opening, debt.closing],
    ['', texts.equity, equity.opening, equity.closing],
    [],
    [
      texts.activities,
      '',
      texts.income,
      texts.expense,
      list.result,
      ...(isPlanned ? [t.budget.name] : []),
    ],
    ...activitiesOf(now, report).flatMap(
      ({ name, rows, income, expenses, budget: net }): Cell[][] => [
        ['', name || t.activity.without, income, expenses, income + expenses, ...plan(net)],
        ...rows.map(({ category, amount, budget }): Cell[] => [
          String(category.number),
          category.name,
          ...(category.kind === 'income' ? [amount, ''] : ['', amount]),
          '',
          ...plan(budget),
        ]),
      ],
    ),
  ]
}
/** The name of a file of `year`, as it is written, which is there however long `name` is. */
export const yearFileName = (name: string, year: string, ending: string) =>
  `${fileName(name)} ${fileName(year)}.${ending}`

export const sheetOf = (of: Kind, data: OfYear): Zipped => ({
  path: yearFileName(t.report[of], yearName(data.books, data.year), 'csv'),
  content: new Blob([csv(cells(of, data))], { type: 'text/csv;charset=utf-8' }),
})

/** How often it is looked for with nothing recorded meanwhile. */
const TRIES = 3
/** The year as it is now, all of one moment, though it is asked for in parts. */
async function loadYear(path: string, year: number): Promise<OfYear> {
  for (let tries = 0; tries < TRIES; tries++) {
    const [report, entries] = await Promise.all([
      api.get<Report>(`${path}/reports/${String(year)}`),
      api.get<Entry[]>(`${path}/entries?year=${String(year)}`),
    ])
    // Last, for what the others are of to be there.
    const books = await api.get<Books>(`${path}/books`)
    if (agree(report, entries)) return { books, year, report, entries }
  }
  throw new ApiError(409, 'changed_meanwhile')
}

/** How many receipts are asked for at once. */
const AT_ONCE = 4

/** All reports and receipts of `year`. `come` is told how many of the receipts have come. */
export async function gatherYear(
  path: string,
  year: number,
  signal: AbortSignal,
  come: (count: number, all: number) => void,
): Promise<Zipped[]> {
  const data = await loadYear(path, year)
  const receipts = receiptFiles(data.books, data.entries)
  // Before they are fetched in vain, with room for the rest.
  if (receipts.reduce((sum, { size }) => sum + size, 0) > MAX_BYTES * 0.95) {
    throw new ApiError(0, 'too_much_to_save')
  }
  const files = KINDS.map((kind) => sheetOf(kind, data))
  const directory = t.report.receipts
  come(0, receipts.length)
  for (let at = 0; at < receipts.length; at += AT_ONCE) {
    const some = receipts.slice(at, at + AT_ONCE)
    const contents = await Promise.all(
      some.map(async ({ id, name }) => ({
        path: `${directory}/${name}`,
        content: await api.file(`${path}/receipts/${id}`, signal),
      })),
    )
    files.push(...contents)
    come(at + some.length, receipts.length)
  }
  return files
}
