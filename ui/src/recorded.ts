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

/** The name of what has just been deleted, whose page is gone, for the one that comes after. */
let deleted: string | undefined
export const noteDeleted = (name: string) => {
  deleted = name
}
export function takeDeleted(): string | undefined {
  const name = deleted
  deleted = undefined
  return name
}
