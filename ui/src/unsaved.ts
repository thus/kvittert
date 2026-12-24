// What is written and not saved, so that it is not lost without one being asked (ConfirmDiscard.vue).
import { nextTick, onUnmounted, shallowRef, watch, type Ref } from 'vue'

export interface Form {
  /** Whether it has something that is not saved. */
  changed: () => boolean
  /** Closes it, as one has chosen to lose that. */
  discard: () => void
  /** While it is being saved, which is waited for before one is asked. */
  saving?: Readonly<Ref<boolean>>
}
const forms = new Set<Form>()

/** Has `form` asked about until the component is gone. */
export function useUnsaved(form: Form): Form {
  forms.add(form)
  onUnmounted(() => forms.delete(form))
  return form
}

const unsaved = () => [...forms].filter((form) => form.changed())
export const anyUnsaved = (): boolean => unsaved().length > 0

/** To be called with the answer, while one is asked. */
export const asking = shallowRef<(discard: boolean) => void>()

/** Whether one is making something for a form to choose (SelectOrNew.vue). */
export const making = shallowRef(false)

/**
 * Waits while one is asked, for nothing to be saved that one is about to discard, and while one makes
 * what is to be chosen.
 */
export async function answered(): Promise<void> {
  while (asking.value || making.value) {
    await new Promise<void>((resolve) => {
      watch(
        [asking, making],
        () => {
          resolve()
        },
        { once: true },
      )
    })
  }
}

async function saved({ saving }: Form): Promise<void> {
  if (!saving?.value) return
  await new Promise<void>((resolve) => {
    const stop = watch(saving, (still) => {
      if (still) return
      stop()
      resolve()
    })
  })
  // For the form to close.
  await nextTick()
}

/** Asks if there is something to lose, in `form` or anywhere, and discards it if one may. */
export async function mayDiscard(form?: Form): Promise<boolean> {
  await Promise.all((form ? [form] : [...forms]).map(saved))
  const losing = form ? [form].filter((each) => each.changed()) : unsaved()
  if (losing.length === 0) return true
  // Of several at once, such as from going back twice, the last is what one answers.
  asking.value?.(false)
  let answer: ((discard: boolean) => void) | undefined
  const discard = await new Promise<boolean>((resolve) => {
    asking.value = answer = resolve
  })
  if (asking.value === answer) asking.value = undefined
  if (discard) for (const each of losing) each.discard()
  return discard
}
