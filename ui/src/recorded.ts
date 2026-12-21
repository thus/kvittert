/** What has just been recorded, for its page to say so once. */
let recorded: string | undefined
export const noteRecorded = (id: string) => {
  recorded = id
}
export function wasRecorded(id: string): boolean {
  const was = recorded === id
  recorded = undefined
  return was
}
