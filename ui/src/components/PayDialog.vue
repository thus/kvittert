<script setup lang="ts">
import { computed, nextTick, reactive, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError } from '../api'
import { idOf, moneyIn, numbered, usePath, type Books, type Entry } from '../books'
import { formatAmount } from '../money'
import { errorText, formatDay, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Records that outlays are paid back, by one payment of all of them. */
const { books, outlays } = defineProps<{ books: Books; outlays: Entry[] }>()
const emit = defineEmits<{ close: []; paid: [] }>()

const id = useId()
const path = `${usePath()}/payments`
/** Of the payment, so that it is made once however often one asks. */
const made = crypto.randomUUID()
const from = new Set(outlays.map(({ payFrom }) => payFrom))
const day = ref(books.today)
const account = ref(from.size === 1 ? (outlays[0]?.payFrom ?? '') : '')
const accounts = moneyIn(books).filter(({ id, closed }) => !closed || id === account.value)
/** The day the last of them was bought, before which they were not paid, or of a year still open. */
const first = outlays.reduce((last, each) => (each.day > last ? each.day : last), books.open)
const total = outlays.reduce((sum, each) => sum + Math.abs(each.total), 0)

const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  // It may be recorded, though the answer never came.
  if (error.value) emit('paid')
  emit('close')
})
const wrongs = reactive({ day: '', account: '' })
const dayField = useTemplateRef<HTMLInputElement>('dayField')
const accountField = useTemplateRef<HTMLSelectElement>('accountField')
const uncertain = computed(
  () => error.value instanceof ApiError && error.value.code === 'unreachable',
)

async function pay() {
  const texts = t.entry.wrong
  wrongs.day =
    day.value === ''
      ? texts.day
      : day.value < first || day.value > books.today
        ? texts.dayRange(formatDay(first))
        : ''
  wrongs.account = account.value ? '' : texts.account
  if (wrongs.day || wrongs.account) {
    await nextTick()
    if (wrongs.day) dayField.value?.focus()
    else accountField.value?.focus()
    return
  }
  const body = {
    id: made,
    day: day.value,
    account: account.value,
    outlays: outlays.map((outlay) => outlay.id),
  }
  if (await run(() => api.post(path, body))) {
    emit('paid')
    close()
  }
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" novalidate @submit.prevent="pay">
      <h2 :id="`${id}-heading`">{{ t.pay.title }}</h2>
      <p>{{ t.pay.text }}</p>
      <ul class="list">
        <li v-for="outlay in outlays" :key="outlay.id">
          <span class="what">{{ idOf(books, outlay) }} {{ outlay.party }}</span>
          <span class="amount">{{ formatAmount(Math.abs(outlay.total)) }}</span>
        </li>
        <li v-if="outlays.length > 1" class="total">
          <span>{{ t.entry.total }}</span>
          <span class="amount">{{ formatAmount(total) }}</span>
        </li>
      </ul>
      <p v-if="error" class="notice bad" role="alert">
        {{ uncertain ? t.entry.uncertain : errorText(error) }}
      </p>
      <div class="fields">
        <div class="field">
          <label :for="`${id}-day`">{{ t.pay.day }}</label>
          <input
            :id="`${id}-day`"
            ref="dayField"
            v-model="day"
            type="date"
            :min="first"
            :max="books.today"
            :aria-invalid="!!wrongs.day"
            :aria-describedby="wrongs.day ? `${id}-day-error` : undefined"
          />
          <p v-if="wrongs.day" :id="`${id}-day-error`" class="field-error small">
            {{ wrongs.day }}
          </p>
        </div>
        <div class="field">
          <label :for="`${id}-account`">{{ t.pay.from }}</label>
          <select
            :id="`${id}-account`"
            ref="accountField"
            v-model="account"
            :aria-invalid="!!wrongs.account"
            :aria-describedby="wrongs.account ? `${id}-account-error` : undefined"
          >
            <option value="" disabled>{{ t.entry.choose }}</option>
            <option v-for="each in accounts" :key="each.id" :value="each.id">
              {{ numbered(each) }}
            </option>
          </select>
          <p v-if="wrongs.account" :id="`${id}-account-error`" class="field-error small">
            {{ wrongs.account }}
          </p>
        </div>
      </div>
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="close">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn primary" :aria-disabled="busy">
          {{ t.pay.register }}
        </button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
dialog {
  width: min(520px, calc(100vw - 32px));
}

.stack {
  gap: 20px;
  padding: 24px;
  overflow: auto;
}

li {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 8px 14px;
}

.what {
  min-width: 0;
  overflow-wrap: anywhere;
}

.total {
  font-weight: 650;
}

.fields {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
  gap: 16px;
  align-items: start;
}
</style>
