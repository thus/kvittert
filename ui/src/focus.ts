import { nextTick, watch } from 'vue'

/** Whether the page was come to from another one here, which leaves the focus nowhere. */
let moved = false
export const noteMove = () => {
  moved = true
}

/** The page itself, if what had the focus is gone. */
export async function focusPage(options?: FocusOptions): Promise<void> {
  await nextTick()
  if (document.activeElement === document.body) document.getElementById('main')?.focus(options)
}

/** Has the focus follow to a page once it is `ready`, as a browser does with one it loads. */
export function followFocus(ready: () => boolean): void {
  const stop = watch(
    ready,
    (now) => {
      if (!now) return
      void nextTick(() => {
        stop()
      })
      if (!moved) return
      // From its top, rather than past what is above what gets the focus.
      window.scrollTo(0, 0)
      void focusPage({ preventScroll: true })
    },
    { immediate: true },
  )
}
