import { describe, expect, it } from 'vitest'

import {
  decode,
  guess,
  isExcel,
  NONE,
  readAccount,
  readAmount,
  readBankNumber,
  readDay,
  readLines,
  readRows,
} from './bankFile'

const read = (text: string) => {
  const rows = readRows(text)
  return readLines(rows, guess(rows))
}

describe('a file from the bank', () => {
  it('is read with what went out and in by itself', () => {
    const text = `"Dato";"Forklaring";"Rentedato";"Ut fra konto";"Inn på konto"\r
"09.10.2026";"Varekjøp Kiwi; Solbakken";"10.10.2026";"1.234,50";""\r
"20.10.2026";"Til: Marte  Betalt: ""FAU-12""";"20.10.2026";"200,00";""\r
"21.10.2026";"Vipps";"21.10.2026";"";"9 600,00"\r\n`
    expect(read(text)).toEqual({
      lines: [
        { day: '2026-10-09', description: 'Varekjøp Kiwi; Solbakken', amount: -123_450 },
        { day: '2026-10-20', description: 'Til: Marte Betalt: "FAU-12"', amount: -20_000 },
        { day: '2026-10-21', description: 'Vipps', amount: 960_000 },
      ],
      unread: [],
    })
  })

  it('is read as DNB Bedrift writes it, after what is of the account', () => {
    const text = `"Konto";"Kontonavn"\r
"1234.56.78903";"FAU Solbakken skole"\r
"Inngående saldo";"Sum inn på konto";"Sum ut av konto";"Disponibelt beløp"\r
"1.000,00";"3.400,00";"-1.250,50";"3.149,50"\r
"Bokført dato";"Forklarende tekst";"Status";"Transaksjonstype";"Rentedato";"Ut";"Inn";"Arkivref.";"Referanse"\r
"11.11.2026";"Fra 1234.56.78902";"B";"Kontoregulering";"12.11.2026";"";"3.400,00";"100000001";"2000001"\r
"03.11.2026";"Marte Lunde";"B";"Overføring innland";"03.11.2026";"-1.250,50";"";"100000002";""\r\n`
    const bytes = Uint8Array.from(text, (char) => char.charCodeAt(0))
    const rows = readRows(decode(bytes.buffer))
    const { skip } = guess(rows)
    const { lines } = read(decode(bytes.buffer))
    expect(readAccount(rows, skip, lines)).toEqual({
      number: '12345678903',
      balance: { day: '2026-11-11', amount: 314_950 },
    })
    // There is no balance to trust where some of it is not read.
    expect(readAccount(rows, skip, lines.slice(1))).toEqual({ number: '12345678903' })
    expect(read(decode(bytes.buffer))).toEqual({
      lines: [
        { day: '2026-11-11', description: 'Fra 1234.56.78902', amount: 340_000 },
        { day: '2026-11-03', description: 'Marte Lunde', amount: -125_050 },
      ],
      unread: [],
    })
  })

  it('is read with one amount, after lines about the account', () => {
    const text = `Kontonummer;1234 56 78901
Periode;01.08.2026 - 31.10.2026
Bokført dato;Rentedato;Beskrivelse;Beløp;Saldo
2026-10-09;2026-10-10;Kiwi;-75,00;1000,00
Sum;;;-75,00;`
    expect(read(text)).toEqual({
      lines: [{ day: '2026-10-09', description: 'Kiwi', amount: -7_500 }],
      unread: [['Sum', '', '', '-75,00', '']],
    })
  })

  it('is read by what is in it where nothing says so', () => {
    const { lines } = read('1,09.10.2026,Kiwi Solbakken,"-75,00"\n2,10.10.2026,Rema,"-1.080,50"')
    expect(lines.map(({ amount }) => amount)).toEqual([-7_500, -108_050])
    expect(lines[0]?.description).toBe('Kiwi Solbakken')
  })

  it('is read by the right one of several amounts', () => {
    const amounts = (text: string) => read(text).lines.map(({ amount }) => amount)
    expect(amounts('Dato;Tekst;Beløp ut;Beløp inn\n9.10.26;A;75,00;\n9.10.26;B;;20,00')).toEqual([
      -7_500, 2_000,
    ])
    expect(amounts('Dato;Tekst;Beløp i valuta;Beløp\n9.10.26;A;-7,00;-75,00')).toEqual([-7_500])
    expect(amounts('Dato;Tekst;Beløp i NOK;Valuta\n9.10.26;A;-75,00;EUR')).toEqual([-7_500])
    expect(amounts('Dato;Tekst;Beløp ut (kr);Beløp inn (kr)\n9.10.26;A;75,00;')).toEqual([-7_500])
    // What was taken back is not what came in.
    expect(amounts('Dato;Tekst;Ut;Inn\n9.10.26;A;;-20,00')).toEqual([-2_000])
  })

  it('tells a number of the bank from one that is mistyped', () => {
    expect(readBankNumber('1234 56 78903')).toBe('12345678903')
    expect(readBankNumber('1234.56.78930')).toBeUndefined()
    expect(readBankNumber('')).toBeUndefined()
  })

  it('has no transactions if it is something else', () => {
    const rows = readRows('Hei\nDette er en tekst')
    expect(guess(rows).columns.day).toBe(NONE)
    expect(isExcel(new TextEncoder().encode('PK..').buffer)).toBe(true)
  })

  it('is read in the letters it is written in', () => {
    const latin = Uint8Array.from([0x42, 0x6c, 0xe5, 0x62, 0xe6, 0x72]).buffer
    expect(decode(latin)).toBe('Blåbær')
    expect(decode(new TextEncoder().encode('\ufeffBlåbær').buffer)).toBe('Blåbær')
  })
})

it('reads days', () => {
  expect(['9.10.26', '09/10/2026', '2026-10-09T10:00'].map(readDay)).toEqual(
    Array(3).fill('2026-10-09'),
  )
  expect(['31.02.2026', '10', '', '1.2.3'].map(readDay)).toEqual(Array(4).fill(undefined))
})

it('reads amounts as banks write them', () => {
  const amounts = ['-1.234,56', '−1 234,56', '-1234.56', '+5', '1,234.5', '1.234', 'kr 12,00']
  expect(amounts.map(readAmount)).toEqual([
    -123_456, -123_456, -123_456, 500, 123_450, 123_400, 1_200,
  ])
  expect(['', '12.10.2026', '1,2,3', 'x'].map(readAmount)).toEqual(Array(4).fill(undefined))
})
