<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef } from 'vue'

import { api } from '../api'
import { idOf, usePath, wordingOf, type Books, type Entry } from '../books'
import { errorText, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Changes what is said of an entry, where `partyLabel` is what its party is to it. */
const { books, entry, partyLabel } = defineProps<{
  books: Books
  entry: Entry
  partyLabel: string
}>()
const emit = defineEmits<{ close: []; reworded: [] }>()

const id = useId()
const path = `${usePath()}/entries/${entry.id}/wording`
const form = useTemplateRef<HTMLFormElement>('form')
const description = ref(entry.description)
const party = ref(entry.party ?? '')
const noReceipt = ref(entry.noReceipt ?? '')
const tried = ref(false)
/** What cannot be blank, by its name. */
const wrongs = computed<Partial<Record<string, string>>>(() => {
  const texts = t.entry.wrong
  if (!tried.value) return {}
  return {
    ...(description.value.trim() ? {} : { description: texts.description }),
    ...(entry.kind !== 'outlay' || party.value.trim() ? {} : { party: texts.party }),
    ...(entry.noReceipt === null || noReceipt.value.trim() ? {} : { noReceipt: texts.noReceipt }),
  }
})
const checked = (name: string) => ({
  id: `${id}-${name}`,
  'aria-invalid': name in wrongs.value,
  'aria-describedby': name in wrongs.value ? `${id}-${name}-error` : undefined,
})
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  // It may be changed, though the answer never came.
  if (error.value) emit('reworded')
  emit('close')
})

async function save() {
  tried.value = true
  if (Object.keys(wrongs.value).length > 0) {
    await nextTick()
    form.value?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus()
    return
  }
  const wording = {
    description: description.value,
    party: party.value,
    noReceipt: noReceipt.value,
    was: wordingOf(entry),
  }
  if (await run(() => api.put(path, wording))) {
    emit('reworded')
    close()
  }
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form ref="form" class="stack" novalidate @submit.prevent="save">
      <h2 :id="`${id}-heading`">{{ t.entry.rewordTitle(idOf(books, entry)) }}</h2>
      <p>{{ t.entry.rewordText }}</p>
      <p v-if="error" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <div class="field">
        <label :for="`${id}-description`">{{ t.entry.description }}</label>
        <input
          v-model="description"
          type="text"
          autocomplete="off"
          :maxlength="Math.max(200, entry.description.length)"
          autofocus
          v-bind="checked('description')"
        />
        <p v-if="wrongs.description" :id="`${id}-description-error`" class="field-error small">
          {{ wrongs.description }}
        </p>
      </div>
      <div v-if="entry.kind !== 'transfer'" class="field">
        <label :for="`${id}-party`"
          >{{ partyLabel }}
          <span v-if="entry.kind !== 'outlay'" class="quiet optional"
            >({{ t.entry.optional }})</span
          ></label
        >
        <input
          v-model="party"
          type="text"
          autocomplete="off"
          maxlength="100"
          v-bind="checked('party')"
        />
        <p v-if="wrongs.party" :id="`${id}-party-error`" class="field-error small">
          {{ wrongs.party }}
        </p>
      </div>
      <div v-if="entry.noReceipt !== null && entry.receipts.length === 0" class="field">
        <label :for="`${id}-noReceipt`">{{ t.entry.noReceipt }}</label>
        <input
          v-model="noReceipt"
          type="text"
          autocomplete="off"
          maxlength="200"
          v-bind="checked('noReceipt')"
        />
        <p v-if="wrongs.noReceipt" :id="`${id}-noReceipt-error`" class="field-error small">
          {{ wrongs.noReceipt }}
        </p>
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

.optional {
  font-weight: 400;
}
</style>
