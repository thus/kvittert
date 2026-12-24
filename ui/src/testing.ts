// What tests of the accounts are of.
import type { Books, Entry } from './books'

export const bank = account('bank', 1920, 'bank', 'Brukskonto')
export const books: Books = {
  prefix: 'FAU',
  begins: '2026-08-01',
  open: '2026-08-01',
  used: true,
  settled: true,
  today: '2026-12-22',
  unpaid: 0,
  unrecorded: 0,
  closings: [],
  budgets: [],
  accounts: [
    bank,
    account('vipps', 1970, 'vipps', 'Vipps'),
    account('owed', 2910, 'owed', 'Skyldige utlegg'),
  ],
  categories: [
    { id: 'sales', number: 3010, kind: 'income', name: 'Kiosk', closed: false, used: true },
    { id: 'food', number: 4010, kind: 'expense', name: 'Mat', closed: false, used: true },
  ],
  activities: [{ id: 'club', name: 'Fredagsklubb', day: null, closed: false, used: true }],
}

function account(
  id: string,
  number: number,
  kind: Books['accounts'][number]['kind'],
  name: string,
) {
  return {
    id,
    number,
    kind,
    name,
    bankNumber: null,
    opening: 0,
    closed: false,
    used: true,
    balance: 0,
  }
}

/** An entry of `kind`, of `total` on the account, for food or sales. */
export function entry(number: number, kind: 'outlay' | 'expense' | 'income', total: number): Entry {
  const category = kind === 'income' ? 'sales' : 'food'
  const of = kind === 'outlay' ? 'owed' : 'bank'
  return {
    id: `entry-${String(number)}`,
    number,
    kind,
    day: '2026-10-09',
    description: 'Pølser',
    party: 'Liv',
    noReceipt: null,
    reason: null,
    account: kind === 'outlay' ? null : 'bank',
    to: null,
    payFrom: kind === 'outlay' ? 'bank' : null,
    total,
    lines: [{ category, activity: 'club', amount: total }],
    postings: [
      { account: of, category: null, activity: null, amount: total },
      { account: null, category, activity: 'club', amount: -total },
    ],
    receipts: [],
    reverses: null,
    reversedBy: null,
    corrects: null,
    correctedBy: null,
    settles: [],
    paidBy: null,
    bankLines: [],
    rewordings: [],
    recordedBy: 'Kari',
    recordedAt: '2026-10-09T10:00:00Z',
  }
}
