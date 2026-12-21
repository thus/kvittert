import { ref, shallowRef, watch, type Ref, type ShallowRef } from 'vue'

import { ApiError, signInAgain } from './api'

export interface Loaded<T> {
  data: ShallowRef<T | undefined>
  error: ShallowRef<unknown>
  reload: () => Promise<void>
}

/**
 * Loads `data` now and whenever `source` changes; the latest load wins. What was there stays if it
 * fails. `load` is given what was loaded last, which is of the latest load that won.
 */
export function useLoad<T>(
  source: () => unknown,
  load: (last: T | undefined) => Promise<T>,
): Loaded<T> {
  const data = shallowRef<T>()
  const error = shallowRef<unknown>()
  let latest = 0

  async function reload(): Promise<void> {
    const current = ++latest
    try {
      const result = await load(data.value)
      if (current !== latest) return
      data.value = result
      error.value = undefined
    } catch (thrown) {
      if (current !== latest || signInAgain(thrown)) return
      error.value = thrown
      // It is gone, or no longer for who is here.
      if (thrown instanceof ApiError && thrown.status === 404) data.value = undefined
    }
  }

  watch(source, () => void reload(), { immediate: true })
  return { data, error, reload }
}

export interface Action {
  busy: Ref<boolean>
  error: ShallowRef<unknown>
  run: (action: () => Promise<void>) => Promise<boolean>
}

/** Runs one change at a time, and keeps what went wrong with the latest. */
export function useAction(): Action {
  const busy = ref(false)
  const error = shallowRef<unknown>()

  async function run(action: () => Promise<void>): Promise<boolean> {
    if (busy.value) return false
    busy.value = true
    error.value = undefined
    try {
      await action()
      return true
    } catch (thrown) {
      error.value = thrown
      return false
    } finally {
      busy.value = false
    }
  }

  return { busy, error, run }
}
