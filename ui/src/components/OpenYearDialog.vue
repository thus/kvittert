<script setup lang="ts">
import { nextTick, ref, useId, useTemplateRef } from 'vue'

import { api } from '../api'
import { usePath, yearName, type Books } from '../books'
import { errorText, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Opens a closed year again, with why. */
const { books, year } = defineProps<{ books: Books; year: number }>()
const emit = defineEmits<{ close: []; changed: [] }>()

const id = useId()
const path = `${usePath()}/years/${String(year)}/opening`
const field = useTemplateRef<HTMLInputElement>('field')
const reason = ref('')
const missing = ref(false)
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  // It may be open, though the answer never came.
  if (error.value) emit('changed')
  emit('close')
})

async function save() {
  missing.value = reason.value.trim() === ''
  if (missing.value) {
    await nextTick()
    field.value?.focus()
    return
  }
  if (await run(() => api.post(path, { reason: reason.value }))) {
    emit('changed')
    close()
  }
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" novalidate @submit.prevent="save">
      <h2 :id="`${id}-heading`">{{ t.closing.openTitle(yearName(books, year)) }}</h2>
      <p>{{ t.closing.openText }}</p>
      <p v-if="error" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <div class="field">
        <label :for="`${id}-reason`">{{ t.closing.openWhy }}</label>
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
          {{ t.closing.openWrong }}
        </p>
      </div>
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="close">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn danger" :aria-disabled="busy">{{ t.closing.open }}</button>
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
