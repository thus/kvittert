<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError } from '../api'
import { idOf, usePath, type Books, type Entry } from '../books'
import { errorText, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Reverses an entry, with why. */
const { books, entry } = defineProps<{ books: Books; entry: Entry }>()
const emit = defineEmits<{ close: []; reversed: [] }>()

const id = useId()
const path = `${usePath()}/entries/${entry.id}/reversal`
const field = useTemplateRef<HTMLInputElement>('field')
/** Of the reversal, so that it is made once however often one asks. */
const made = crypto.randomUUID()
const reason = ref('')
const missing = ref(false)
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  // It may be reversed, though the answer never came.
  if (error.value) emit('reversed')
  emit('close')
})
const before = computed(
  () => error.value instanceof ApiError && error.value.code === 'already_recorded',
)

async function reverse() {
  missing.value = reason.value.trim() === ''
  if (missing.value) {
    await nextTick()
    field.value?.focus()
    return
  }
  if (await run(() => api.post(path, { id: made, reason: reason.value }))) {
    emit('reversed')
    close()
  }
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" novalidate @submit.prevent="reverse">
      <h2 :id="`${id}-heading`">{{ t.entry.reverseTitle(idOf(books, entry)) }}</h2>
      <p>{{ t.entry.reverseText }}</p>
      <p v-if="error" class="notice bad" role="alert">
        {{ before ? t.entry.reversedBefore : errorText(error) }}
      </p>
      <div class="field">
        <label :for="`${id}-reason`">{{ t.entry.reverseWhy }}</label>
        <input
          :id="`${id}-reason`"
          ref="field"
          v-model="reason"
          type="text"
          autocomplete="off"
          maxlength="200"
          autofocus
          :aria-invalid="missing"
          :aria-describedby="missing ? `${id}-error` : undefined"
        />
        <p v-if="missing" :id="`${id}-error`" class="field-error small">
          {{ t.entry.wrong.reason }}
        </p>
      </div>
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="close">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn danger" :aria-disabled="busy">
          {{ t.entry.reverse }}
        </button>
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
