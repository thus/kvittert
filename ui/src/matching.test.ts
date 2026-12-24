import { expect, it } from 'vitest'

import { numbersIn, suggest, type BankLine } from './matching'
import { bank, books, entry } from './testing'

const line = (id: string, amount: number, description = 'Overføring', day = '2026-10-12') =>
  ({
    id,
    account: 'bank',
    day,
    description,
    amount,
    entry: null,
    skipped: false,
  }) satisfies BankLine
/** What each is, as "pays 1 2" or "is 3". */
const told = (...of: Parameters<typeof suggest>) =>
  Object.fromEntries(
    [...suggest(...of)].map(([id, found]) => [
      id,
      'is' in found
        ? `is ${String(found.is.number)}`
        : 'moves' in found
          ? `moves ${found.moves.id}`
          : `pays ${found.pays.map(({ number }) => number).join(' ')}`,
    ]),
  )

it('finds IDs however they are written', () => {
  expect(numbersIn('FAU', 'Til Marte: FAU-12, fau 13 og FAU12')).toEqual([12, 13])
  expect(numbersIn('FAU', 'XFAU-12 NAUFAU-1 FAU')).toEqual([])
})

it('knows a payment by its IDs, and else by what only one outlay is of', () => {
  const outlays = [entry(1, 'outlay', -100), entry(2, 'outlay', -100), entry(3, 'outlay', -70)]
  const lines = [line('a', -100), line('b', -200, 'FAU-1 FAU-2'), line('c', -70)]
  expect(told(books, lines, outlays)).toEqual({ b: 'pays 1 2', c: 'pays 3' })
  // Two that are owed as much are not guessed between, nor is a wrong amount.
  expect(told(books, [line('a', -100), line('b', -90, 'FAU-1')], outlays)).toEqual({})
  // Nor is one that names another.
  expect(told(books, [line('a', -70, 'FAU-1')], outlays)).toEqual({})
  // The one that is left is not one of two.
  expect(told(books, [line('a', -100), line('b', -100, 'FAU-1')], outlays)).toEqual({
    b: 'pays 1',
    a: 'pays 2',
  })
  const paid = { ...entry(3, 'outlay', -70), paidBy: { id: 'p', number: 4, day: '', account: '' } }
  expect(told(books, [line('c', -70)], [paid])).toEqual({})
})

it('knows a payment by the name of who is paid', () => {
  const owed = (number: number, total: number, party: string) => ({
    ...entry(number, 'outlay', total),
    party,
  })
  const outlays = [
    owed(1, -100, 'Marte Lunde'),
    owed(2, -100, 'Jonas Strand'),
    owed(3, -60, 'Ingrid Solberg'),
    owed(4, -30, 'Ingrid Solberg'),
  ]
  const lines = [line('a', -100, 'Jonas Emil Strand'), line('b', -90, 'INGRID SOLBERG')]
  expect(told(books, lines, outlays)).toEqual({ a: 'pays 2', b: 'pays 3 4' })
  // Part of a name is not enough, nor are two of as much to the same one told apart.
  expect(told(books, [line('a', -100, 'Marte Strand')], outlays)).toEqual({})
  const twice = [owed(1, -100, 'Marte Lunde'), owed(2, -100, 'Marte Lunde')]
  expect(told(books, [line('a', -100, 'Marte Lunde')], twice)).toEqual({})
  // Nor is it what is owed to another.
  const others = [owed(1, -60, 'Marte Lunde'), owed(2, -100, 'Jonas Strand')]
  expect(told(books, [line('a', -100, 'Marte Lunde')], others)).toEqual({})
  // It goes before something else of as much, which is left for its own line.
  const shop = { ...entry(5, 'expense', -100), party: 'Kiwi Solbakken' }
  const both = [line('a', -100, 'Marte Lunde'), line('b', -100, 'Varekjøp Kiwi')]
  expect(told(books, both, [owed(1, -100, 'Marte Lunde'), shop])).toEqual({
    a: 'pays 1',
    b: 'is 5',
  })
  // Also of what is recorded, however near in time another is.
  const recorded = [
    { ...entry(5, 'expense', -100), party: 'Marte Lunde' },
    { ...entry(6, 'expense', -100), party: 'Jonas Strand', day: '2026-10-12' },
  ]
  expect(told(books, [line('a', -100, 'Marte Lunde')], recorded)).toEqual({ a: 'is 5' })
})

it('knows money that is moved between accounts by their numbers', () => {
  const savings = { ...bank, id: 'savings', number: 1930, bankNumber: '12345678903' }
  const own = { ...books, accounts: [{ ...bank, bankNumber: '12345678911' }, savings] }
  const lines = [
    line('a', 500, 'Fra 1234.56.78903'),
    line('b', 500, 'Fra 1234.56.78938'),
    line('c', -5, 'Gebyr 1234.56.78911'),
  ]
  expect(told(own, lines, [])).toEqual({ a: 'moves savings' })
  const posting = (account: string, amount: number) => ({
    account,
    category: null,
    activity: null,
    amount,
  })
  const moved = {
    ...entry(1, 'income', 500),
    kind: 'transfer' as const,
    postings: [posting('bank', 500), posting('savings', -500)],
  }
  // Once it is recorded from the one, it is there for the other.
  expect(told(own, lines.slice(0, 1), [moved])).toEqual({ a: 'is 1' })
  const from = { ...line('d', -500, 'Til 12345678911'), account: 'savings' }
  expect(told(own, [from], [moved])).toEqual({ d: 'is 1' })
  // Something else of as much is not it.
  expect(told(own, lines.slice(0, 1), [entry(2, 'income', 500)])).toEqual({ a: 'moves savings' })
  const closed = { ...own, accounts: [bank, { ...savings, closed: true }] }
  expect(told(closed, lines.slice(0, 1), [])).toEqual({})
})

it('knows an outlay by the ID it had before it was corrected', () => {
  const wrong = {
    ...entry(1, 'outlay', -75),
    correctedBy: { id: '', number: 3 },
    reversedBy: { id: '', number: 2 },
  }
  const right = { ...entry(3, 'outlay', -75), corrects: { id: '', number: 1 } }
  expect(told(books, [line('a', -75, 'FAU-1')], [wrong, right])).toEqual({ a: 'pays 3' })
})

it('knows which of two payments that are alike a line is of', () => {
  const payment = (number: number, outlay: number) => ({
    ...entry(number, 'expense', -75),
    kind: 'payment' as const,
    settles: [{ id: '', number: outlay }],
  })
  const outlays = [entry(1, 'outlay', -75), entry(2, 'outlay', -75)].map((outlay) => ({
    ...outlay,
    paidBy: { id: '', number: 0, day: '', account: '' },
  }))
  const lines = [line('a', -75, 'FAU-2'), line('b', -75, 'FAU-1')]
  expect(told(books, lines, [...outlays, payment(3, 1), payment(4, 2)])).toEqual({
    a: 'is 4',
    b: 'is 3',
  })
  // One that names nothing does not take what a later one names, nor is a wrong ID in the way.
  const plain = [line('a', -75, 'Kiwi', '2026-10-09'), line('b', -75, 'FAU-1')]
  expect(told(books, plain, [...outlays, payment(3, 1)])).toEqual({ b: 'is 3' })
  expect(told(books, [line('a', -75, 'FAU-2')], [...outlays, payment(3, 1)])).toEqual({
    a: 'is 3',
  })
})

it('knows what is recorded already, once and within some days', () => {
  const bought = [entry(1, 'expense', -75), { ...entry(2, 'expense', -75), day: '2026-10-12' }]
  const lines = [line('a', -75), line('b', -75), line('c', -75)]
  expect(told(books, lines, bought)).toEqual({ a: 'is 2', b: 'is 1' })
  expect(told(books, [line('a', -75, '', '2026-11-12')], bought)).toEqual({})
  const recorded = { ...line('x', -75), entry: { id: 'entry-2', number: 2 } }
  expect(told(books, [recorded, line('a', -75)], bought)).toEqual({ a: 'is 1' })
  expect(told(books, [{ ...line('a', -75), account: 'vipps' }], bought)).toEqual({})
})

it('looks for what is of a closed year as the next begins, too', () => {
  const closed = { ...books, open: '2026-10-01' }
  const lines = [line('a', -100, 'Kiwi', '2026-08-12')]
  const later = { ...entry(1, 'expense', -100), day: '2026-10-02' }
  expect(told(closed, lines, [later])).toEqual({ a: 'is 1' })
  expect(told(books, lines, [later])).toEqual({})
  expect(told(closed, lines, [{ ...later, day: '2026-08-13' }])).toEqual({ a: 'is 1' })
  // Also an outlay that was left out, and is recorded in the next.
  const outlay = { ...entry(1, 'outlay', -100), day: '2026-10-01' }
  expect(told(closed, lines, [outlay])).toEqual({ a: 'pays 1' })
  expect(told(books, lines, [outlay])).toEqual({})
})
