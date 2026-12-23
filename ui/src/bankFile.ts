// Reads the CSV files that banks let one download. They differ between banks, and from one year to
// the next, so what is found is shown before it is used, and one can choose the columns oneself.

export interface BankFileLine {
  day: string
  description: string
  /** In øre: less than nothing for what went out. */
  amount: number
}

/** Which columns have what: either one amount with its sign, or what went out and in by itself. */
export interface Columns {
  day: number
  description: number
  amount: number
  out: number
  in: number
}
/** Of a column there is not. */
export const NONE = -1

/** The text of a file: UTF-8, or as older programs write it. */
export function decode(bytes: ArrayBuffer): string {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  } catch {
    return new TextDecoder('windows-1252').decode(bytes)
  }
}

/** Whether it is an Excel file, which is not a text. */
export function isExcel(bytes: ArrayBuffer): boolean {
  const [first, second] = new Uint8Array(bytes.slice(0, 2))
  return (first === 0x50 && second === 0x4b) || (first === 0xd0 && second === 0xcf)
}

function rowsBy(separator: string, text: string): string[][] {
  const rows: string[][] = []
  let row: string[] = []
  let cell = ''
  let quoted = false
  const endCell = () => {
    row.push(cell.trim())
    cell = ''
  }
  const endRow = () => {
    endCell()
    if (row.some((each) => each !== '')) rows.push(row)
    row = []
  }
  for (let at = 0; at < text.length; at++) {
    const char = text.charAt(at)
    if (quoted) {
      if (char !== '"') cell += char
      else if (text.charAt(at + 1) === '"') {
        cell += '"'
        at++
      } else quoted = false
    } else if (char === '"' && cell.trim() === '') {
      cell = ''
      quoted = true
    } else if (char === separator) endCell()
    else if (char === '\n') endRow()
    else if (char !== '\r') cell += char
  }
  endRow()
  return rows
}

/** The cells of each row that has any, by the separator that gives the most of them. */
export function readRows(text: string): string[][] {
  const width = (rows: string[][]) => {
    const widths = rows.map((row) => row.length).sort((a, b) => a - b)
    return widths[Math.floor(widths.length / 2)] ?? 0
  }
  return [';', '\t', ',']
    .map((separator) => rowsBy(separator, text))
    .reduce((best, rows) => (width(rows) > width(best) ? rows : best))
}

/** As `2026-10-09`, of "09.10.2026", "9.10.26", "09/10/2026" or "2026-10-09". */
export function readDay(text: string): string | undefined {
  const iso = /^(\d{4})-(\d{2})-(\d{2})(?:[T ].*)?$/.exec(text)
  const local = /^(\d{1,2})[./-](\d{1,2})[./-](\d{4}|\d{2})$/.exec(text)
  const [year, month, day] = iso
    ? [iso[1], iso[2], iso[3]]
    : [local?.[3]?.padStart(4, '20'), local?.[2], local?.[1]]
  if (!year || !month || !day) return undefined
  const written = `${year}-${month.padStart(2, '0')}-${day.padStart(2, '0')}`
  const date = new Date(`${written}T00:00:00Z`)
  // Not the 31st of February, which would be read as one in March.
  return !Number.isNaN(date.getTime()) && date.toISOString().startsWith(written)
    ? written
    : undefined
}

/** The øre of "-1.234,56", "1 234,56", "-1234.5" or "1234", as banks write them. */
export function readAmount(text: string): number | undefined {
  const bare = text.replace(/[\s']|kr\.?|NOK/gi, '').replace('−', '-')
  const [, sign, whole = '', part = ''] =
    /^([+-]?)(\d+|\d{1,3}(?:[.,]\d{3})+)(?:[.,](\d{1,2}))?$/.exec(bare) ?? []
  if (sign === undefined) return undefined
  const amount = Number(whole.replace(/[.,]/g, '')) * 100 + Number(part.padEnd(2, '0'))
  return sign === '-' ? -amount : amount
}

/** What columns are called, the best first. */
const NAMES: Record<keyof Columns, RegExp[]> = {
  day: [/^bokf/, /^(dato|date)\b/, /^(transaksjonsdato|booking)/],
  description: [/^(forklaring|beskrivelse|description)/, /^(tekst|text|melding)/, /tekst|detalj/],
  // Not one in a currency, nor what only went out or in.
  amount: [
    /^(beløp|amount)$/,
    /^(beløp|amount)(?!.*\b(ut|inn|out)\b).*\b(nok|kr)\b/,
    /^(beløp|amount)(?!.*(valuta|currency|\b(ut|inn|out|in)\b))/,
  ],
  out: [/^(beløp |amount )?(ut|out)\b/, /^(uttak|debet|debit|belastet)/],
  in: [/^(beløp |amount )?(inn|in)\b/, /^(innskudd|kredit|credit|godskrevet)/],
}

export interface Guess {
  columns: Columns
  /** How many rows there are before the first of a transaction. */
  skip: number
}

/** Where things are in `rows`, by what the columns are called or else by what is in them. */
export function guess(rows: string[][]): Guess {
  const find = (row: string[], names: RegExp[]) => {
    for (const name of names) {
      const at = row.findIndex((cell) => name.test(cell.toLowerCase()))
      if (at !== NONE) return at
    }
    return NONE
  }
  for (const [index, row] of rows.slice(0, 20).entries()) {
    const columns: Columns = {
      day: find(row, NAMES.day),
      description: find(row, NAMES.description),
      amount: find(row, NAMES.amount),
      out: find(row, NAMES.out),
      in: find(row, NAMES.in),
    }
    if (columns.day !== NONE && isWhole(columns)) {
      // One that has both is best read by the one with a sign.
      if (columns.amount !== NONE) columns.out = columns.in = NONE
      return { columns, skip: index + 1 }
    }
  }

  const skip = Math.max(
    0,
    rows.findIndex((row) => row.some((cell) => readDay(cell) !== undefined)),
  )
  const sample = rows.slice(skip, skip + 50)
  const width = Math.max(0, ...sample.map((row) => row.length))
  const share = (at: number, is: (cell: string) => boolean) =>
    sample.filter((row) => is(row[at] ?? '')).length / Math.max(1, sample.length)
  const all = Array.from({ length: width }, (_, at) => at)
  const day = all.find((at) => share(at, (cell) => readDay(cell) !== undefined) > 0.8) ?? NONE
  const amount =
    all.find((at) => share(at, (cell) => /[.,]\d\d$/.test(cell) && !readDay(cell)) > 0.8) ?? NONE
  const long = (at: number) => sample.reduce((sum, row) => sum + (row[at] ?? '').length, 0)
  const description = all
    .filter((at) => at !== day && share(at, (cell) => /\p{L}{2}/u.test(cell)) > 0.5)
    .reduce((best, at) => (best === NONE || long(at) > long(best) ? at : best), NONE)
  return { columns: { day, description, amount, out: NONE, in: NONE }, skip }
}

/** The 11 digits of a number in a Norwegian bank, as of "1234.56.78903", if `text` is one. */
export function readBankNumber(text: string): string | undefined {
  const bare = text.replace(/[\s.]/g, '')
  const weights = [5, 4, 3, 2, 7, 6, 5, 4, 3, 2, 1]
  // The last digit tells whether the others are right.
  return /^\d{11}$/.test(bare) &&
    weights.reduce((sum, weight, at) => sum + weight * Number(bare[at]), 0) % 11 === 0
    ? bare
    : undefined
}
export const writeBankNumber = (number: string) =>
  number.replace(/^(\d{4})(\d{2})(\d{5})$/, '$1.$2.$3')

/** What a file has of its account before the transactions, as that of DNB Bedrift. */
export function readAccount(
  rows: string[][],
  skip: number,
  lines: BankFileLine[],
): { number?: string; balance?: { day: string; amount: number } } {
  const below = (name: RegExp): string => {
    for (const [index, row] of rows.slice(0, Math.max(0, skip - 1)).entries()) {
      const at = row.findIndex((cell) => name.test(cell.toLowerCase()))
      if (at !== NONE) return rows[index + 1]?.[at] ?? ''
    }
    return ''
  }
  const number = readBankNumber(below(/^konto(nummer)?$/))
  const opening = readAmount(below(/^inngående saldo/))
  const into = readAmount(below(/^sum inn\b/))
  const out = readAmount(below(/^sum ut\b/))
  const day = lines.reduce((last, line) => (line.day > last ? line.day : last), '')
  const told = { ...(number ? { number } : {}) }
  if (!day || opening === undefined || into === undefined || out === undefined) return told
  const moved = into - Math.abs(out)
  // Only if all that it sums up is read.
  if (lines.reduce((sum, { amount }) => sum + amount, 0) !== moved) return told
  return { ...told, balance: { day, amount: opening + moved } }
}

/** Whether lines can be read by `columns`. */
export const isWhole = ({ day, description, amount, out, in: into }: Columns) =>
  day !== NONE && description !== NONE && (amount !== NONE || (out !== NONE && into !== NONE))

/** `text` as the server takes it: on one line, and of no more than `most` characters. */
export const lineOf = (text: string, most: number) =>
  text
    .replace(/[\s\p{Cc}]+/gu, ' ')
    .trim()
    .slice(0, most)

/** The transactions in `rows`, and the rows that are not read as one. */
export function readLines(
  rows: string[][],
  { columns, skip }: Guess,
): { lines: BankFileLine[]; unread: string[][] } {
  const lines: BankFileLine[] = []
  const unread: string[][] = []
  for (const row of rows.slice(skip)) {
    const cell = (at: number) => row[at] ?? ''
    const day = readDay(cell(columns.day))
    const description = lineOf(cell(columns.description), 500)
    let amount: number | undefined
    if (columns.amount !== NONE) amount = readAmount(cell(columns.amount))
    else {
      // Some write what went out with a sign, and some without.
      const [out, into] = [readAmount(cell(columns.out)), readAmount(cell(columns.in))]
      if (out !== undefined || into !== undefined) {
        amount = (into ?? 0) - Math.abs(out ?? 0)
      }
    }
    if (day && description && amount) lines.push({ day, description, amount })
    else unread.push(row)
  }
  return { lines, unread }
}
