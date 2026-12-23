// Compares what the bank says there is on an account with the accounts, and tells what sets them
// apart.
import type { Account, Entry } from './books'
import type { BankLine } from './matching'

export interface Balance {
  day: string
  amount: number
}

export interface Reconciled {
  day: string
  bank: number
  /** What the accounts say there was at the end of that day. */
  books: number
  /** Transactions that are not recorded, set aside, or recorded on a later day than the bank's. */
  open: Part
  skipped: Part
  later: Part
  /** Entries that the bank has on a later day. */
  ahead: Part
  /** Entries that no transaction is linked to, and what they come to. */
  unseen: { entries: Entry[]; sum: number }
  /** What is left: another opening balance, or transactions that are not uploaded. */
  rest: number
}
interface Part {
  count: number
  sum: number
}

/** The bank's latest balance of `account`, of `imports` with the latest first. */
export function latestBalance(
  imports: { account: string; balance: Balance | null }[],
  account: string,
): Balance | undefined {
  return imports
    .flatMap((each) => (each.account === account && each.balance ? [each.balance] : []))
    .reduce<Balance | undefined>(
      (best, each) => (best && best.day >= each.day ? best : each),
      undefined,
    )
}

export function reconcile(
  account: Account,
  { day, amount: bank }: Balance,
  allLines: BankLine[],
  entries: Entry[],
): Reconciled {
  const lines = allLines.filter((line) => line.account === account.id && line.day <= day)
  const on = (entry: Entry) =>
    entry.postings.reduce((sum, each) => sum + (each.account === account.id ? each.amount : 0), 0)
  const days = new Map(entries.map((entry) => [entry.id, entry.day]))
  const part = (is: (line: BankLine) => boolean): Part => {
    const those = lines.filter(is)
    return { count: those.length, sum: those.reduce((sum, { amount }) => sum + amount, 0) }
  }
  const until = entries.filter((entry) => entry.day <= day && on(entry) !== 0)
  const seen = new Set(lines.map(({ entry }) => entry?.id))
  const linked = new Set(
    allLines.flatMap((line) => (line.account === account.id && line.entry ? [line.entry.id] : [])),
  )
  // One that is reversed is so on the same day, and the two come to nothing.
  const notYet = until.filter(
    ({ id, kind, reversedBy }) => kind !== 'reversal' && !reversedBy && !seen.has(id),
  )
  const ahead = notYet.filter(({ id }) => linked.has(id))
  const unseen = notYet.filter(({ id }) => !linked.has(id))
  const sumOn = (of: Entry[]) => of.reduce((sum, entry) => sum + on(entry), 0)
  return {
    day,
    bank,
    books: account.opening + sumOn(until),
    open: part(({ entry, skipped }) => !entry && !skipped),
    skipped: part(({ skipped }) => skipped),
    later: part(({ entry }) => entry !== null && (days.get(entry.id) ?? '') > day),
    ahead: { count: ahead.length, sum: sumOn(ahead) },
    unseen: { entries: unseen, sum: sumOn(unseen) },
    rest: bank - account.opening - part(() => true).sum,
  }
}
