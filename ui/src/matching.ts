// Guesses what records each transaction of the bank, for the treasurer to confirm.
import { isUnpaid, openDay, type Account, type Books, type Entry, type Reference } from './books'

/** As the server tells it (server/src/api/bank.rs). */
export interface BankLine {
  id: string
  account: string
  day: string
  description: string
  amount: number
  entry: Reference | null
  skipped: boolean
}

/** What a line may be: payment of outlays, an entry there is, or money moved to or from `moves`. */
export type Suggestion = { pays: Entry[] } | { is: Entry } | { moves: Account }

/** How long after the bank, or before, one may have recorded it. */
const DAYS = 7
const DAY = 24 * 60 * 60 * 1000
const apart = (a: string, b: string) => Math.abs(Date.parse(a) - Date.parse(b)) / DAY

/** The numbers of the IDs in `text`, as of "FAU-12" and "fau 12". */
export function numbersIn(prefix: string, text: string): number[] {
  const ids = text.matchAll(new RegExp(`(?<![A-Z0-9])${prefix}[\\s-]{0,3}(\\d+)`, 'gi'))
  return [...new Set([...ids].map(([, number]) => Number(number)))]
}

/** The numbers of the outlays that `text` has the IDs of, or of what each was corrected to. */
function outlaysIn(books: Books, entries: Entry[], text: string): Set<number> {
  const outlays = new Map(
    entries.filter(({ kind }) => kind === 'outlay').map((outlay) => [outlay.number, outlay]),
  )
  const found = new Set<number>()
  for (let number of numbersIn(books.prefix, text)) {
    let corrected = outlays.get(number)?.correctedBy
    while (corrected) {
      number = corrected.number
      corrected = outlays.get(number)?.correctedBy
    }
    if (outlays.has(number)) found.add(number)
  }
  return found
}

const wordsOf = (text: string) => text.toLowerCase().match(/[\p{L}\p{N}]+/gu) ?? []

/** Whether `text` has the whole name of who `entry` is of. The bank may add a middle name. */
function isTo({ party }: Entry, text: string): boolean {
  const name = wordsOf(party ?? '')
  const words = new Set(wordsOf(text))
  return name.length > 0 && name.every((word) => words.has(word))
}

/** The other account of the organization that `line` has the number of, if money can be moved there. */
export function otherAccount(books: Books, line: BankLine): Account | undefined {
  const numbers = line.description.match(/(?<!\d)\d{4}[. ]?\d{2}[. ]?\d{5}(?!\d)/g) ?? []
  const digits = new Set(numbers.map((number) => number.replace(/\D/g, '')))
  return books.accounts.find(
    ({ id, bankNumber, closed }) =>
      id !== line.account && !closed && bankNumber !== null && digits.has(bankNumber),
  )
}

/** What `lines` that are not recorded may be, by their ids. Nothing is suggested for two of them. */
export function suggest(
  books: Books,
  lines: BankLine[],
  entries: Entry[],
): Map<string, Suggestion> {
  const found = new Map<string, Suggestion>()
  const unpaid = new Set(entries.filter(isUnpaid))
  const linked = new Set(lines.map(({ entry, account }) => `${entry?.id ?? ''} ${account}`))
  const open = lines
    .filter(({ entry, skipped }) => !entry && !skipped)
    .sort((a, b) => a.day.localeCompare(b.day))
    .map((line) => ({ line, named: outlaysIn(books, entries, line.description) }))

  /** How far `entry` is from the line, or from the day that one would record it on. */
  const away = ({ day }: BankLine, entry: Entry) =>
    Math.min(apart(entry.day, day), apart(entry.day, openDay(books, day)))
  const pay = (line: BankLine, outlays: Entry[]) => {
    found.set(line.id, { pays: outlays })
    for (const outlay of outlays) unpaid.delete(outlay)
  }
  /** Finds the entry nearest in time that is `like` it and of as much on the account. */
  const link = (line: BankLine, like: (entry: Entry) => boolean = () => true) => {
    const [nearest] = entries
      .filter(
        (entry) =>
          entry.kind !== 'reversal' &&
          !entry.reversedBy &&
          !linked.has(`${entry.id} ${line.account}`) &&
          away(line, entry) <= DAYS &&
          entry.postings.some(
            ({ account, amount }) => account === line.account && amount === line.amount,
          ) &&
          like(entry),
      )
      .sort((a, b) => away(line, a) - away(line, b))
    if (!nearest) return
    found.set(line.id, { is: nearest })
    linked.add(`${nearest.id} ${line.account}`)
  }

  // Those with IDs first, for none of what they name to be taken by one that only is of as much.
  for (const { line, named } of open) {
    const outlays = [...unpaid]
      .filter(({ number, day }) => named.has(number) && day <= openDay(books, line.day))
      .sort((a, b) => a.number - b.number)
    const total = outlays.reduce((sum, outlay) => sum + outlay.total, 0)
    if (outlays.length > 0 && total === line.amount) pay(line, outlays)
    else link(line, ({ settles }) => settles.some(({ number }) => named.has(number)))
  }
  // Then what is between accounts, of which the other may have been recorded from.
  for (const { line } of open) {
    const other = found.has(line.id) ? undefined : otherAccount(books, line)
    if (!other) continue
    link(
      line,
      ({ kind, postings }) =>
        kind === 'transfer' && postings.some(({ account }) => account === other.id),
    )
    if (!found.has(line.id)) found.set(line.id, { moves: other })
  }
  // Then by name, which may be all that the bank tells of a payment.
  for (const { line, named } of open) {
    if (!found.has(line.id)) link(line, (entry) => isTo(entry, line.description))
    if (found.has(line.id) || named.size > 0) continue
    const owed = [...unpaid]
      .filter((outlay) => outlay.day <= openDay(books, line.day) && isTo(outlay, line.description))
      .sort((a, b) => a.number - b.number)
    const alike = owed.filter(({ total }) => total === line.amount)
    const total = owed.reduce((sum, outlay) => sum + outlay.total, 0)
    if (alike.length === 1) pay(line, alike)
    else if (alike.length === 0 && owed.length > 0 && total === line.amount) pay(line, owed)
  }
  // And last by the amount alone, unless it names someone else who is owed.
  for (const { line } of open) if (!found.has(line.id)) link(line)
  for (const { line, named } of open) {
    if (found.has(line.id) || named.size > 0) continue
    const [outlay, another] = [...unpaid].filter(
      ({ total, day }) => total === line.amount && day <= openDay(books, line.day),
    )
    if (!outlay || another) continue
    const toAnother = [...unpaid].some((each) => isTo(each, line.description))
    if (isTo(outlay, line.description) || !toAnother) pay(line, [outlay])
  }
  return found
}
