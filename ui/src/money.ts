// Amounts are whole øre everywhere; here they are read and written as people do.
import { t } from './text'

/** The most there can be in one place, as the server takes it. */
const MOST = 10_000_000_000

/**
 * The øre of what someone wrote, as "1 234,50", "1.234,50" or "1234.5", or undefined if it is not an
 * amount. A mark with three digits after it is of thousands, in any language.
 */
export function parseAmount(text: string): number | undefined {
  const bare = text
    .replace(/\s/g, ' ')
    .replace(/^ *(kr\.?)? *| *(kr\.?)? *$/gi, '')
    .replace(/[.,]-$/, '')
  const [, whole, thousands, decimal, part = ''] =
    /^(0|[1-9]\d*|[1-9]\d{0,2}([., ])\d{3}(?:\2\d{3})*)(?:([.,])(\d{1,2}))?$/.exec(bare) ?? []
  // One mark is not both.
  if (whole === undefined || (thousands !== undefined && thousands === decimal)) return undefined
  const amount = Number(whole.replace(/[., ]/g, '')) * 100 + Number(part.padEnd(2, '0'))
  return amount <= MOST ? amount : undefined
}

/** As "−1 234,50". */
export const formatAmount = (amount: number): string =>
  new Intl.NumberFormat(t.locale, { minimumFractionDigits: 2 }).format(
    // Not less than nothing, as in "−0,00".
    amount / 100 + 0,
  )

/** As it is written in a field, without what keeps thousands apart. */
export const writeAmount = (amount: number): string =>
  new Intl.NumberFormat(t.locale, { minimumFractionDigits: 2, useGrouping: false }).format(
    amount / 100 + 0,
  )
