// What remains to be done in a year before it is closed, as the server tells it
// (server/src/api/years.rs).
import { numbered, type Books, type Reference } from './books'
import { formatAmount } from './money'
import { formatDay, t } from './text'

export interface Remains {
  unrecorded: number
  unpaid: number
  withoutReceipt: number
  accounts: {
    id: string
    balance: number
    /** The day it is compared with the bank on: the last, or that of the bank's latest balance. */
    day: string | null
    /** What the bank had more than the accounts then, if it has told. */
    apart: number | null
    /** Entries until then that no transaction is linked to. */
    unseen: (Reference & { amount: number })[]
    /** How many there are after it. */
    later: number
    /** Whether any transactions until then are set aside. */
    aside: boolean
  }[]
}

export interface Check {
  key: string
  what: string
  amount?: number
  /** Entries that the bank does not have, and may be why. */
  unseen?: Reference[]
  hint?: string
  /** Where to do something about it. */
  to?: string
  /** Whether the year cannot be closed before something is done. */
  stops: boolean
}

/** What to tell of `remains`, that which stops the closing first. */
export function checksOf(books: Books, year: number, lastDay: string, remains: Remains): Check[] {
  const { unrecorded, unpaid, withoutReceipt } = remains
  const checks: Check[] = []
  const count = (key: string, many: number, what: string, to: string, stops = false) => {
    if (many > 0) checks.push({ key, what, to, stops })
  }
  count('unrecorded', unrecorded, t.closing.unrecorded(unrecorded), '/bank', true)
  for (const { id, balance, day, apart, unseen, later, aside } of remains.accounts) {
    const account = books.accounts.find((each) => each.id === id)
    if (!account) continue
    const name = numbered(account)
    if (apart !== null) {
      if (apart === 0) {
        if (day === null || day >= lastDay) continue
        const what = t.closing.checkedTo(name, formatDay(day))
        checks.push({ key: id, what, hint: t.closing.later(later), to: '/bank', stops: false })
        continue
      }
      const rest = unseen.reduce((sum, { amount }) => sum + amount, apart)
      checks.push({
        key: id,
        what: t.closing.apart(name),
        amount: Math.abs(apart),
        unseen,
        hint:
          rest === 0
            ? t.closing.unseenHint
            : [t.closing.rest(formatAmount(Math.abs(rest))), aside && t.closing.aside]
                .filter(Boolean)
                .join(' '),
        to: '/bank',
        stops: true,
      })
    } else if (account.kind === 'bank' || account.kind === 'savings') {
      // One that nothing was ever of need not be looked up.
      if (balance === 0 && !account.used) continue
      checks.push({ key: id, what: t.closing.unchecked(name), amount: balance, stops: false })
    } else if (balance !== 0) {
      const what = account.kind === 'vipps' ? t.closing.onItsWay(name) : t.closing.cash(name)
      checks.push({ key: id, what, amount: balance, stops: false })
    }
  }
  count('unpaid', unpaid, t.closing.unpaid(unpaid), '/outlays')
  count(
    'receipts',
    withoutReceipt,
    t.closing.withoutReceipt(withoutReceipt),
    `/entries?year=${String(year)}`,
  )
  return checks.sort((one, other) => Number(other.stops) - Number(one.stops))
}
