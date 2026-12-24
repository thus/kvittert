// The accounts, as the server tells them (server/src/api/books.rs and entries.rs).
import { inject, provide, type InjectionKey } from 'vue'

import { api } from './api'
import { useOrganization } from './session'
import { t } from './text'
import { useLoad, type Loaded } from './useLoad'

/** `owed` is what is owed for outlays, of which there is one, where money never is. */
export type AccountKind = 'bank' | 'savings' | 'vipps' | 'cash' | 'owed'
/** Those one can make. */
export const ACCOUNT_KINDS: readonly AccountKind[] = ['bank', 'savings', 'vipps', 'cash']
export type Direction = 'income' | 'expense'

export interface Account {
  id: string
  number: number
  kind: AccountKind
  name: string
  /** That of the bank, of 11 digits. */
  bankNumber: string | null
  /** What was there as the accounts begin. */
  opening: number
  /** No longer offered for new entries. */
  closed: boolean
  /** Whether anything is of it, or it is what is owed, so that it cannot be deleted. */
  used: boolean
  balance: number
}

export interface Category {
  id: string
  number: number
  kind: Direction
  name: string
  closed: boolean
  /** Whether anything is recorded with it, so that it cannot be deleted. */
  used: boolean
}

/** What money is for, such as a summer party or a weekly club. */
export interface Activity {
  id: string
  name: string
  /** If it is of one. */
  day: string | null
  closed: boolean
  /** Whether anything is recorded with it, so that it cannot be deleted. */
  used: boolean
}

/** What is made or changed in a dialog: `item` is what it is now, if it is one. */
export type Item =
  | { of: 'accounts'; item?: Account }
  | { of: 'categories'; kind: Direction; item?: Category }
  | { of: 'activities'; item?: Activity }

export interface Closing {
  /** The calendar year it begins in. */
  year: number
  by: string
  at: string
}

export interface Books {
  /** What IDs begin with. */
  prefix: string
  /** The first day of the accounts, and of a year. */
  begins: string
  /** The first day of the first year that is not closed, before which nothing is recorded. */
  open: string
  /** Whether anything is recorded. */
  used: boolean
  /** Whether neither `prefix` nor `begins` can change, also as there are transactions. */
  settled: boolean
  today: string
  /** How many outlays are to be paid. */
  unpaid: number
  /** How many transactions of the bank are neither recorded nor set aside. */
  unrecorded: number
  /** The years that are closed, the latest first. */
  closings: Closing[]
  /** The years that there is a budget for, by the year they begin in. */
  budgets: number[]
  accounts: Account[]
  categories: Category[]
  activities: Activity[]
}

export interface Receipt {
  id: string
  name: string
  mediaType: string
  size: number
}

export interface Line {
  category: string
  activity: string | null
  /** What it does to the result: less than nothing for an expense. */
  amount: number
}

export interface Reference {
  id: string
  number: number
}

/** A line of an entry as it is posted: debit is more than nothing, and credit less. */
export interface Posting {
  account: string | null
  category: string | null
  activity: string | null
  amount: number
}

export type EntryKind = Direction | 'outlay' | 'payment' | 'transfer' | 'reversal'
/** Those one records by the form. */
export type NewKind = Exclude<EntryKind, 'payment' | 'reversal'>
export const NEW_KINDS: readonly NewKind[] = ['outlay', 'expense', 'income', 'transfer']

/** What is said of an entry, which can change without another entry. */
export interface Wording {
  description: string
  party: string | null
  noReceipt: string | null
}

export const wordingOf = ({ description, party, noReceipt }: Wording): Wording => ({
  description,
  party,
  noReceipt,
})

export interface Entry extends Wording {
  id: string
  number: number
  kind: EntryKind
  day: string
  reason: string | null
  /** Where the money was or came; nowhere for an outlay. */
  account: string | null
  /** Where it was moved. */
  to: string | null
  /** Where an outlay is to be paid back from. */
  payFrom: string | null
  /** What came to `to`, or else what it does to the account or to what is owed. */
  total: number
  lines: Line[]
  postings: Posting[]
  receipts: Receipt[]
  reverses: Reference | null
  reversedBy: Reference | null
  corrects: Reference | null
  correctedBy: Reference | null
  /** The outlays a payment is of. */
  settles: Reference[]
  /** What an outlay is paid by. */
  paidBy: (Reference & { day: string; account: string }) | null
  /** The transactions of the bank that it records. */
  bankLines: string[]
  /** What it said before, the latest first. */
  rewordings: { by: string; at: string; was: Wording }[]
  recordedBy: string
  recordedAt: string
}

/** Where the API has what is of the organization. */
export const usePath = () => `/api/organizations/${useOrganization()?.id ?? ''}`

const BOOKS: InjectionKey<Loaded<Books>> = Symbol('books')

/** What entries are recorded with, for the page and what is on it. */
export function loadBooks(): Loaded<Books> {
  const path = usePath()
  const books = useLoad(
    () => null,
    () => api.get<Books>(`${path}/books`),
  )
  provide(BOOKS, books)
  return books
}

/** What the page around has loaded, and shows this only once it has. */
export function useBooks(): Loaded<Books> {
  const books = inject(BOOKS)
  if (!books) throw new Error('no accounts are loaded')
  return books
}

/** As "FAU-142", which is written in the payment and wherever else it is told of. */
export const idOf = (books: Books, { number }: Pick<Reference, 'number'>) =>
  `${books.prefix}-${String(number)}`

const monthOf = (day: string) => Number(day.slice(5, 7))
/** The calendar year in which the year that `day` is of begins. */
export function yearOf(books: Books, day: string): number {
  const year = Number(day.slice(0, 4))
  return monthOf(day) < monthOf(books.begins) ? year - 1 : year
}

/** As "2026/27", or "2026" if it is that year. */
export const yearName = (books: Books, year: number) =>
  monthOf(books.begins) === 1
    ? String(year)
    : `${String(year)}/${String((year + 1) % 100).padStart(2, '0')}`

/** The day to record what happened on `day`: what is of a closed year is so as the next begins. */
export const openDay = ({ open }: Books, day: string) => (day < open ? open : day)

/** Those there are accounts of, the latest first. */
export function years(books: Books): number[] {
  const first = yearOf(books, books.begins)
  const last = Math.max(first, yearOf(books, books.today))
  return Array.from({ length: last - first + 1 }, (_, index) => last - index)
}

/** Where money can be. */
export const moneyIn = (books: Books) => books.accounts.filter(({ kind }) => kind !== 'owed')

/** As "1920 Brukskonto". */
export const numbered = ({ number, name }: { number: number; name: string }) =>
  `${String(number)} ${name}`

/** The first number from `first` that neither an account nor a category has. */
export function freeNumber(books: Books, first: number, step = 1): number {
  const taken = new Set([...books.accounts, ...books.categories].map(({ number }) => number))
  let number = first
  while (taken.has(number)) number += step
  return number
}

/** What names of things in `books` are, by their ids. */
export const nameIn = (all: readonly { id: string; name: string }[], id: string | null) =>
  all.find((each) => each.id === id)?.name ?? ''

/** The accounts an entry is of, as "Vipps → Brukskonto": of an outlay, where it is paid from. */
export const accountsOf = (books: Books, { account, to, payFrom }: Entry) =>
  [account ?? payFrom, to]
    .filter((each) => each !== null)
    .map((each) => nameIn(books.accounts, each))
    .join(' → ')

/** Whether an outlay is to be paid. */
export const isUnpaid = ({ kind, reversedBy, paidBy }: Entry) =>
  kind === 'outlay' && !reversedBy && !paidBy

/** What has become of an entry, or else what it is, if that is not plain from its amount. */
export function stateOf(entry: Entry): string {
  if (entry.correctedBy) return t.entry.isCorrected
  if (entry.reversedBy) return t.entry.isReversed
  if (entry.kind === 'outlay') return entry.paidBy ? t.entry.isPaid : t.entry.isUnpaid
  return entry.kind === 'income' || entry.kind === 'expense' ? '' : t.entry.kinds[entry.kind]
}
