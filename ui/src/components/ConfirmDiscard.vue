<script setup lang="ts">
import { onMounted, useId, useTemplateRef } from 'vue'

import { t } from '../text'

const emit = defineEmits<{ answer: [discard: boolean] }>()
const id = useId()
const dialog = useTemplateRef<HTMLDialogElement>('dialog')
/** Closed by itself, so that the focus goes back to where it was. */
function discard() {
  emit('answer', true)
  dialog.value?.close()
}
onMounted(() => dialog.value?.showModal())
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @close="emit('answer', false)">
    <div class="stack">
      <h2 :id="`${id}-heading`">{{ t.discardTitle }}</h2>
      <p>{{ t.discardText }}</p>
      <div class="actions">
        <button type="button" class="btn danger" @click="discard">
          {{ t.discard }}
        </button>
        <button type="button" class="btn primary" autofocus @click="dialog?.close()">
          {{ t.keepWriting }}
        </button>
      </div>
    </div>
  </dialog>
</template>

<style scoped>
dialog {
  width: min(440px, calc(100vw - 32px));
}

.stack {
  padding: 20px;
}
</style>
