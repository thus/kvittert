// The accounts, as the server tells them (server/src/api/books.rs and entries.rs).
import { inject, provide, type InjectionKey } from 'vue'

import { api } from './api'
import { useOrganization } from './session'
import { t } from './text'
import { useLoad, type Loaded } from './useLoad'

export type AccountKind = 'bank' | 'savings' | 'vipps' | 'cash'
export const ACCOUNT_KINDS: readonly AccountKind[] = ['bank', 'savings', 'vipps', 'cash']
export type Direction = 'income' | 'expense'

export interface Account {
  id: string
  kind: AccountKind
  name: string
  /** What was there as the accounts begin. */
  opening: number
  /** No longer offered for new entries. */
  closed: boolean
  balance: number
}

export interface Category {
  id: string
  kind: Direction
  name: string
  closed: boolean
}

export interface OurEvent {
  id: string
  name: string
  day: string
  income: number
  expenses: number
}

export interface Books {
  /** What IDs begin with. */
  prefix: string
  /** The first day of the accounts, and of a year. */
  begins: string
  /** Whether anything is recorded, so that neither can change. */
  used: boolean
  today: string
  accounts: Account[]
  categories: Category[]
  events: OurEvent[]
}

export interface Receipt {
  id: string
  name: string
  mediaType: string
  size: number
}

export interface Line {
  category: string
  event: string | null
  /** What it does to the result: less than nothing for an expense. */
  amount: number
}

export interface Reference {
  id: string
  number: number
}

export interface Entry {
  id: string
  number: number
  kind: Direction | 'reversal'
  day: string
  description: string
  party: string | null
  noReceipt: string | null
  reason: string | null
  account: string
  /** What it does to the account. */
  total: number
  lines: Line[]
  receipts: Receipt[]
  reverses: Reference | null
  reversedBy: Reference | null
  corrects: Reference | null
  correctedBy: Reference | null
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

/** Those there are accounts of, the latest first. */
export function years(books: Books): number[] {
  const first = yearOf(books, books.begins)
  const last = Math.max(first, yearOf(books, books.today))
  return Array.from({ length: last - first + 1 }, (_, index) => last - index)
}

/** `events` by the year each is in, the latest first. */
export function eventsByYear(books: Books): { year: number; events: OurEvent[] }[] {
  const byYear = new Map<number, OurEvent[]>()
  for (const event of books.events) {
    const year = yearOf(books, event.day)
    byYear.set(year, [...(byYear.get(year) ?? []), event])
  }
  return [...byYear].map(([year, events]) => ({ year, events })).sort((a, b) => b.year - a.year)
}

/** What names of things in `books` are, by their ids. */
export const nameIn = (all: readonly { id: string; name: string }[], id: string | null) =>
  all.find((each) => each.id === id)?.name ?? ''

/** What an entry is of, its categories and then its events, as "Mat, Høstfest", each once. */
export function aboutLines(books: Books, { lines }: Entry): string {
  const names = [
    ...lines.map(({ category }) => nameIn(books.categories, category)),
    ...lines.map(({ event }) => nameIn(books.events, event)),
  ]
  return [...new Set(names.filter(Boolean))].join(', ')
}

/** What has become of an entry, if anything. */
export function stateOf(entry: Entry): string {
  if (entry.kind === 'reversal') return t.entry.reversal
  if (entry.correctedBy) return t.entry.isCorrected
  return entry.reversedBy ? t.entry.isReversed : ''
}
