<script setup lang="ts">
import { nextTick, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError, type Organization } from '../api'
import { errorText, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Gives an organization another name. */
const { organization } = defineProps<{ organization: Pick<Organization, 'id' | 'name'> }>()
const emit = defineEmits<{ close: []; renamed: [name: string]; unsure: [] }>()

const id = useId()
const field = useTemplateRef<HTMLInputElement>('field')
const name = ref(organization.name)
const { busy, error, run } = useAction()
/** Whether it is the name that the server refused. */
const wrong = ref(false)
const { hold, closed, close } = useDialog(busy, () => {
  // It may be changed, though the answer never came.
  if (error.value && !wrong.value) emit('unsure')
  emit('close')
})

async function save() {
  if (
    await run(() => api.put(`/api/organizations/${organization.id}/name`, { name: name.value }))
  ) {
    // As the server has it.
    emit('renamed', name.value.trim().split(/\s+/).join(' '))
    close()
    return
  }
  wrong.value =
    error.value instanceof ApiError && ['required', 'too_long'].includes(error.value.code)
  await nextTick()
  if (wrong.value) field.value?.focus()
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" novalidate @submit.prevent="save">
      <h2 :id="`${id}-heading`">{{ t.rename }}</h2>
      <p v-if="error && !wrong" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <div class="field">
        <label :for="`${id}-name`">{{ t.setUp.name }}</label>
        <input
          :id="`${id}-name`"
          ref="field"
          v-model="name"
          type="text"
          autocomplete="off"
          maxlength="100"
          autofocus
          :aria-invalid="wrong && !!error"
          :aria-describedby="wrong && error ? `${id}-error ${id}-hint` : `${id}-hint`"
        />
        <p v-if="wrong && error" :id="`${id}-error`" class="field-error small">
          {{ errorText(error) }}
        </p>
        <p :id="`${id}-hint`" class="hint">{{ t.renameHint }}</p>
      </div>
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="close">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn primary" :aria-disabled="busy">{{ t.save }}</button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
dialog {
  width: min(480px, calc(100vw - 32px));
}

.stack {
  gap: 20px;
  padding: 24px;
  overflow: auto;
}
</style>
