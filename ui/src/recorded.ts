/** What has just been recorded, for the page one comes to to say so once. */
let recorded: string | undefined
export const noteRecorded = (id: string) => {
  recorded = id
}
export function takeRecorded(): string | undefined {
  const id = recorded
  recorded = undefined
  return id
}
