<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError } from '../api'
import {
  ACCOUNT_KINDS,
  useBooks,
  usePath,
  type Account,
  type Category,
  type Direction,
  type OurEvent,
} from '../books'
import { parseAmount, writeAmount } from '../money'
import { errorText, formatDay, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Makes or changes an account, a category or an event: `item` is what it is now, if it is one. */
export type Item =
  | { of: 'accounts'; item?: Account }
  | { of: 'categories'; kind: Direction; item?: Category }
  | { of: 'events'; item?: OurEvent }
const { what } = defineProps<{ what: Item }>()
const emit = defineEmits<{ close: []; saved: [] }>()

const id = useId()
const path = `${usePath()}/${what.of}`
const { data: books } = useBooks()
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  // It may be made, though the answer never came.
  if (error.value) emit('saved')
  emit('close')
})
const nameField = useTemplateRef<HTMLInputElement>('nameField')
const openingField = useTemplateRef<HTMLInputElement>('openingField')
const dayField = useTemplateRef<HTMLInputElement>('dayField')

const account = what.of === 'accounts' ? what.item : undefined
const name = ref(what.item?.name ?? '')
const kind = ref(account?.kind ?? 'bank')
const opening = ref(writeAmount(account?.opening ?? 0))
const day = ref(what.of === 'events' ? (what.item?.day ?? '') : '')
const inUse = ref(what.of === 'events' || !what.item?.closed)

const title = computed(() => {
  if (what.item) return t.setting.change(what.item.name)
  if (what.of === 'accounts') return t.setting.newAccount
  return what.of === 'events' ? t.event.new : t.setting.newCategory[what.kind]
})
const NAME = ['required', 'too_long', 'name_taken']
const code = computed(() => (error.value instanceof ApiError ? error.value.code : ''))
const wrongName = computed(() => NAME.includes(code.value))
const wrongOpening = computed(() => code.value === 'not_an_amount')
const wrongDay = computed(() => code.value === 'not_a_day')
const elsewhere = computed(
  () => error.value !== undefined && !wrongName.value && !wrongOpening.value && !wrongDay.value,
)

function body(): object {
  const closed = !inUse.value
  if (what.of === 'categories') return { name: name.value, kind: what.kind, closed }
  if (what.of === 'events') {
    if (day.value === '') throw new ApiError(422, 'not_a_day')
    return { name: name.value, day: day.value }
  }
  const amount = parseAmount(opening.value)
  if (amount === undefined) throw new ApiError(422, 'not_an_amount')
  return { name: name.value, kind: kind.value, opening: amount, closed }
}

async function save() {
  const ok = await run(async () => {
    if (name.value.trim() === '') throw new ApiError(422, 'required')
    if (what.item) await api.put(`${path}/${what.item.id}`, body())
    else await api.post(path, body())
  })
  if (ok) {
    emit('saved')
    close()
    return
  }
  await nextTick()
  if (wrongName.value) nameField.value?.focus()
  else if (wrongOpening.value) openingField.value?.focus()
  else if (wrongDay.value) dayField.value?.focus()
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" novalidate @submit.prevent="save">
      <h2 :id="`${id}-heading`">{{ title }}</h2>
      <p v-if="elsewhere" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <div v-if="what.of === 'accounts'" class="field">
        <label :for="`${id}-kind`">{{ t.setting.kind }}</label>
        <select :id="`${id}-kind`" v-model="kind">
          <option v-for="each in ACCOUNT_KINDS" :key="each" :value="each">
            {{ t.setting.kinds[each] }}
          </option>
        </select>
      </div>
      <div class="field">
        <label :for="`${id}-name`">{{ t.setting.name }}</label>
        <input
          :id="`${id}-name`"
          ref="nameField"
          v-model="name"
          type="text"
          autocomplete="off"
          maxlength="80"
          autofocus
          :aria-invalid="wrongName"
          :aria-describedby="wrongName ? `${id}-name-error` : undefined"
        />
        <p v-if="wrongName" :id="`${id}-name-error`" class="field-error small">
          {{ errorText(error) }}
        </p>
      </div>
      <div v-if="what.of === 'accounts' && books" class="field">
        <label :for="`${id}-opening`">{{ t.setting.opening(formatDay(books.begins)) }}</label>
        <input
          :id="`${id}-opening`"
          ref="openingField"
          v-model="opening"
          type="text"
          inputmode="decimal"
          autocomplete="off"
          :aria-invalid="wrongOpening"
          :aria-describedby="wrongOpening ? `${id}-opening-error` : undefined"
        />
        <p v-if="wrongOpening" :id="`${id}-opening-error`" class="field-error small">
          {{ errorText(error) }}
        </p>
      </div>
      <div v-if="what.of === 'events'" class="field">
        <label :for="`${id}-day`">{{ t.event.day }}</label>
        <input
          :id="`${id}-day`"
          ref="dayField"
          v-model="day"
          type="date"
          :aria-invalid="wrongDay"
          :aria-describedby="wrongDay ? `${id}-day-error` : undefined"
        />
        <p v-if="wrongDay" :id="`${id}-day-error`" class="field-error small">
          {{ errorText(error) }}
        </p>
      </div>
      <div v-if="what.of !== 'events' && what.item">
        <label class="check">
          <input
            type="checkbox"
            :checked="!inUse"
            :aria-describedby="`${id}-closed`"
            @change="inUse = !inUse"
          />
          {{ t.setting.closed }}
        </label>
        <p :id="`${id}-closed`" class="hint">{{ t.setting.closedHint }}</p>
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

h2 {
  overflow-wrap: anywhere;
}
</style>
