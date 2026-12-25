// Receipts as files (server/src/api/receipts.rs).

/** Of one, as the server takes it. */
export const MAX_BYTES = 20 * 1024 * 1024

/** For the file picker, which on a phone also offers the camera. */
export const ACCEPT = 'application/pdf,image/jpeg,image/png,image/webp'

/** As "830 kB" or "1,2 MB", or in GB. */
export function formatSize(bytes: number, locale: string): string {
  const number = (value: number, digits: number) =>
    new Intl.NumberFormat(locale, { maximumFractionDigits: digits }).format(value)
  if (bytes < 1024 * 1024) return `${number(Math.max(1, Math.round(bytes / 1024)), 0)} kB`
  if (bytes < 1024 ** 3) return `${number(bytes / 1024 ** 2, 1)} MB`
  return `${number(bytes / 1024 ** 3, 1)} GB`
}
