import { effectScope, ref } from 'vue'
import { expect, test, vi } from 'vitest'

import { asking, mayDiscard, useUnsaved } from './unsaved'

test('asks of what is not saved, also if it is asked again meanwhile', async () => {
  expect(await mayDiscard()).toBe(true)
  let written = true
  const discard = vi.fn(() => {
    written = false
  })
  vi.spyOn(console, 'warn').mockImplementation(() => undefined)
  effectScope().run(() => useUnsaved({ changed: () => written, discard }))

  const first = mayDiscard()
  await vi.waitUntil(() => asking.value)
  const second = mayDiscard()
  expect(await first).toBe(false)
  await vi.waitUntil(() => asking.value)
  asking.value?.(false)
  expect(await second).toBe(false)
  expect(asking.value).toBeUndefined()
  expect(discard).not.toHaveBeenCalled()

  const third = mayDiscard()
  await vi.waitUntil(() => asking.value)
  asking.value?.(true)
  expect(await third).toBe(true)
  expect(discard).toHaveBeenCalledOnce()
  expect(await mayDiscard()).toBe(true)
})

test('waits for what is being saved, and asks only if it was not', async () => {
  const saving = ref(true)
  let written = true
  const form = { changed: () => written, discard: () => undefined, saving }
  const may = mayDiscard(form)
  await Promise.resolve()
  expect(asking.value).toBeUndefined()
  written = false
  saving.value = false
  expect(await may).toBe(true)
})
