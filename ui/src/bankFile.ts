// Reads the CSV files that banks let one download. They differ between banks, and from one year to
// the next, so what is found is shown before it is used, and one can choose the columns oneself.

export interface BankFileLine {
  day: string
  description: string
  /** In øre: less than nothing for what went out. */
  amount: number
  /** The number of the account it is on, in a file that may be of several. */
  number?: string
}

/** Which columns have what: either one amount with its sign, or what went out and in by itself. */
export interface Columns {
  day: number
  description: number
  amount: number
  out: number
  in: number
  /** The number of the account, if each row has it. */
  account: number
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
  account: [/^konto(nummer)?$/],
}

/** Where a cell of `rows` is that is called `name`. */
function findCell(rows: string[][], name: RegExp): { index: number; at: number } | undefined {
  for (const [index, row] of rows.entries()) {
    const at = row.findIndex((cell) => name.test(cell.toLowerCase()))
    if (at !== NONE) return { index, at }
  }
  return undefined
}

/** The accounts that are listed in `top`, each on a row of its own: their names by number. */
function listed(top: string[][]): Map<string, string> {
  const names = new Map<string, string>()
  const head = findCell(top, /^konto(nummer)?$/)
  if (!head) return names
  const named = top[head.index]?.findIndex((cell) => /^kontonavn$/i.test(cell)) ?? NONE
  for (const row of top.slice(head.index + 1)) {
    const number = readBankNumber(row[head.at] ?? '')
    if (number === undefined) break
    names.set(number, row[named] ?? '')
  }
  return names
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
      account: find(row, NAMES.account),
    }
    if (columns.day !== NONE && isWhole(columns)) {
      // One that has both is best read by the one with a sign.
      if (columns.amount !== NONE) columns.out = columns.in = NONE
      // Only where the accounts are listed first: elsewhere it may be of who was paid.
      if (listed(rows.slice(0, index)).size === 0) columns.account = NONE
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
  return { columns: { day, description, amount, out: NONE, in: NONE, account: NONE }, skip }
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

/** What a file has of one account. */
export interface FilePart {
  /** Its number and name in the bank, if the file tells. */
  number?: string
  name?: string
  lines: BankFileLine[]
  /** What there is after the last of `lines`. */
  balance?: { day: string; amount: number }
}

export const lastDay = (lines: BankFileLine[]): string =>
  lines.reduce((last, line) => (line.day > last ? line.day : last), '')

export interface Parts {
  parts: FilePart[]
  /** Whether the file is of several accounts, also if only one of them has transactions. */
  several: boolean
  /** Whether it does not tell which of them each line is on, so that there are no parts. */
  mixed: boolean
  /** Whether the file says that more or less went in and out. */
  apart: boolean
}

/**
 * `lines` by the account they are on, with what the file has of the accounts before them, as that
 * of DNB Bedrift.
 */
export function readParts(rows: string[][], skip: number, lines: BankFileLine[]): Parts {
  const top = rows.slice(0, Math.max(0, skip - 1))
  const sum = (name: RegExp) => {
    const found = findCell(top, name)
    return found && readAmount(rows[found.index + 1]?.[found.at] ?? '')
  }

  const names = listed(top)
  const several = names.size > 1
  // Not one of them is guessed.
  if (several && lines.some(({ number }) => number === undefined)) {
    return { parts: [], several, mixed: true, apart: false }
  }
  const only = names.size === 1 ? [...names.keys()][0] : undefined
  const byNumber = new Map<string, BankFileLine[]>()
  for (const line of lines) {
    const number = line.number ?? only ?? ''
    const its = byNumber.get(number)
    if (its) its.push(line)
    else byNumber.set(number, [line])
  }
  const parts = [...byNumber].map(([number, its]): FilePart => {
    const name = names.get(number)
    return { ...(number ? { number } : {}), ...(name ? { name } : {}), lines: its }
  })

  const opening = sum(/^inngående saldo/)
  const into = sum(/^sum inn\b/)
  const out = sum(/^sum ut\b/)
  if (into === undefined || out === undefined)
    return { parts, several: several || parts.length > 1, mixed: false, apart: false }
  const moved = into - Math.abs(out)
  const apart = lines.reduce((total, { amount }) => total + amount, 0) !== moved
  const [part] = parts
  // Only if all that it sums up is read, and is of one account.
  if (part && parts.length === 1 && names.size <= 1 && opening !== undefined && !apart) {
    part.balance = { day: lastDay(lines), amount: opening + moved }
  }
  return { parts, several: several || parts.length > 1, mixed: false, apart }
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
    const number = columns.account === NONE ? undefined : readBankNumber(cell(columns.account))
    const known = columns.account === NONE || number !== undefined
    if (day && description && amount && known) {
      lines.push({ day, description, amount, ...(number ? { number } : {}) })
    } else unread.push(row)
  }
  return { lines, unread }
}
