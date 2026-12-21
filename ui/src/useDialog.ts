import { onMounted, useTemplateRef, type Ref } from 'vue'

/**
 * The dialog of a component, by its template's `ref="dialog"`, open while the component is there. It
 * stays while a change is under way (`busy`), whose outcome is told in it: `@cancel="hold"` and
 * `@close="closed"`.
 */
export function useDialog(busy: Readonly<Ref<boolean>>, onClosed: () => void) {
  const dialog = useTemplateRef<HTMLDialogElement>('dialog')
  onMounted(() => dialog.value?.showModal())
  const hold = (event: Event) => {
    if (busy.value) event.preventDefault()
  }
  const closed = () => {
    // Some browsers close it even so.
    if (busy.value) dialog.value?.showModal()
    else onClosed()
  }
  const close = () => {
    if (!busy.value) dialog.value?.close()
  }
  return { hold, closed, close }
}
