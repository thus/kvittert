<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef, watch } from 'vue'

import { api, ApiError } from '../api'
import {
  ACCOUNT_KINDS,
  useBooks,
  usePath,
  freeNumber,
  type AccountKind,
  type Activity,
  type Category,
  type Direction,
  type Item,
} from '../books'
import { writeBankNumber } from '../bankFile'
import { parseAmount, writeAmount } from '../money'
import { errorText, formatDay, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Makes or changes an account, a category or an activity. */
const { what } = defineProps<{ what: Item }>()
/** `saved` tells of a category or an activity that is new. */
const emit = defineEmits<{
  close: []
  saved: [made?: Category | Activity]
  deleted: [name: string]
}>()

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
const bankNumberField = useTemplateRef<HTMLInputElement>('bankNumberField')
const numberField = useTemplateRef<HTMLInputElement>('numberField')

const account = what.of === 'accounts' ? what.item : undefined
const name = ref(what.item?.name ?? '')
const kind = ref(account?.kind ?? 'bank')
const owed = account?.kind === 'owed'
const bankNumber = ref(account?.bankNumber ? writeBankNumber(account.bankNumber) : '')
const inBank = computed(() => kind.value === 'bank' || kind.value === 'savings')
/** Where the numbers of each begin. */
const FIRST: Record<AccountKind | Direction, number> = {
  bank: 1920,
  savings: 1930,
  vipps: 1970,
  cash: 1900,
  owed: 2910,
  income: 3010,
  expense: 4010,
}
const proposed = (of: AccountKind | Direction) =>
  books.value
    ? String(freeNumber(books.value, FIRST[of], of in t.setting.newCategory ? 10 : 1))
    : ''
const number = ref(
  what.of === 'activities'
    ? ''
    : what.item
      ? String(what.item.number)
      : proposed(what.of === 'categories' ? what.kind : kind.value),
)
watch(kind, (now, before) => {
  // Not over one that is written.
  if (!what.item && number.value === proposed(before)) number.value = proposed(now)
})
const numberHint = computed(() => {
  if (what.of === 'activities') return ''
  if (what.of === 'categories') return t.setting.numberHints[what.kind]
  return t.setting.numberHints[owed ? 'owed' : 'account']
})
const opening = ref(writeAmount(account?.opening ?? 0))
/** Whether a closed year begins with it, so that it stays. */
const openingStays = (books.value?.closings.length ?? 0) > 0
/** Whether it can still be deleted. */
const unused = what.item?.used === false && !(openingStays && !!account?.opening)
const day = ref(what.of === 'activities' ? (what.item?.day ?? '') : '')
const inUse = ref(!what.item?.closed)

const title = computed(() => {
  if (what.item) return t.setting.change(what.item.name)
  if (what.of === 'accounts') return t.setting.newAccount
  return what.of === 'activities' ? t.activity.new : t.setting.newCategory[what.kind]
})
/** Whether to tell that categories are best kept few. */
const fewer = what.of === 'categories' && !what.item
const NAME = ['required', 'too_long', 'name_taken']
const code = computed(() => (error.value instanceof ApiError ? error.value.code : ''))
const wrongName = computed(() => NAME.includes(code.value))
const wrongNumber = computed(() => ['number_taken', 'not_a_number'].includes(code.value))
const wrongBankNumber = computed(() =>
  ['not_a_bank_number', 'bank_number_taken'].includes(code.value),
)
const wrongOpening = computed(() => code.value === 'not_an_amount')
const elsewhere = computed(
  () =>
    error.value !== undefined &&
    !wrongName.value &&
    !wrongOpening.value &&
    !wrongNumber.value &&
    !wrongBankNumber.value,
)

function body(): object {
  const closed = !inUse.value
  if (what.of === 'activities') return { name: name.value, day: day.value || null, closed }
  // One that is not a number is refused as one that is not of the kind.
  const numbered = { number: /^\d{1,4}$/.test(number.value.trim()) ? Number(number.value) : 0 }
  if (what.of === 'categories') return { ...numbered, name: name.value, kind: what.kind, closed }
  const amount = parseAmount(opening.value)
  if (amount === undefined) throw new ApiError(422, 'not_an_amount')
  return {
    ...numbered,
    name: name.value,
    kind: kind.value,
    bankNumber: bankNumber.value,
    opening: amount,
    closed,
  }
}

/** What was made, as the accounts have it. */
function asMade(id: string): Category | Activity | undefined {
  const made = { id, name: name.value.trim(), closed: false, used: false }
  if (what.of === 'activities') return { ...made, day: day.value || null }
  if (what.of === 'categories') return { ...made, number: Number(number.value), kind: what.kind }
  return undefined
}

async function save() {
  let made: Category | Activity | undefined
  const ok = await run(async () => {
    if (name.value.trim() === '') throw new ApiError(422, 'required')
    if (what.item) await api.put(`${path}/${what.item.id}`, body())
    else made = asMade((await api.post<{ id: string }>(path, body())).id)
  })
  if (ok) {
    emit('saved', made)
    close()
    return
  }
  await nextTick()
  if (wrongName.value) nameField.value?.focus()
  else if (wrongOpening.value) openingField.value?.focus()
  else if (wrongNumber.value) numberField.value?.focus()
  else if (wrongBankNumber.value) bankNumberField.value?.focus()
}

async function remove() {
  const { item } = what
  if (!item) return
  const ok = await run(async () => {
    try {
      await api.delete(`${path}/${item.id}`)
    } catch (thrown) {
      // Gone already, as by another try whose answer never came.
      if (!(thrown instanceof ApiError && thrown.status === 404)) throw thrown
    }
  })
  if (!ok) return
  emit('deleted', item.name)
  close()
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" novalidate @submit.prevent="save">
      <h2 :id="`${id}-heading`">{{ title }}</h2>
      <p v-if="elsewhere" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <div v-if="what.of === 'accounts' && !owed" class="field">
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
          :aria-describedby="
            [wrongName && `${id}-name-error`, fewer && `${id}-name-hint`]
              .filter(Boolean)
              .join(' ') || undefined
          "
        />
        <p v-if="wrongName" :id="`${id}-name-error`" class="field-error small">
          {{ errorText(error) }}
        </p>
        <p v-if="fewer" :id="`${id}-name-hint`" class="hint">{{ t.setting.newCategoryHint }}</p>
      </div>
      <div v-if="what.of !== 'activities'" class="field">
        <label :for="`${id}-number`">{{ t.setting.number }}</label>
        <input
          :id="`${id}-number`"
          ref="numberField"
          v-model="number"
          type="text"
          inputmode="numeric"
          autocomplete="off"
          maxlength="4"
          :aria-invalid="wrongNumber"
          :aria-describedby="`${id}-number-hint`"
        />
        <p :id="`${id}-number-hint`" :class="wrongNumber ? 'field-error small' : 'hint'">
          {{ wrongNumber ? `${errorText(error)} ` : '' }}{{ numberHint }}
        </p>
      </div>
      <div v-if="what.of === 'accounts' && inBank" class="field">
        <label :for="`${id}-bank-number`"
          >{{ t.setting.bankNumber }}
          <span class="quiet optional">({{ t.entry.optional }})</span></label
        >
        <input
          :id="`${id}-bank-number`"
          ref="bankNumberField"
          v-model="bankNumber"
          type="text"
          inputmode="numeric"
          autocomplete="off"
          maxlength="20"
          :aria-invalid="wrongBankNumber"
          :aria-describedby="`${id}-bank-number-hint`"
        />
        <p :id="`${id}-bank-number-hint`" :class="wrongBankNumber ? 'field-error small' : 'hint'">
          {{ wrongBankNumber ? errorText(error) : t.setting.bankNumberHint }}
        </p>
      </div>
      <div v-if="what.of === 'accounts' && books && !owed" class="field">
        <label :for="`${id}-opening`">{{ t.setting.opening(formatDay(books.begins)) }}</label>
        <input
          :id="`${id}-opening`"
          ref="openingField"
          v-model="opening"
          type="text"
          inputmode="decimal"
          autocomplete="off"
          :aria-invalid="wrongOpening"
          :readonly="openingStays"
          :aria-describedby="
            wrongOpening ? `${id}-opening-error` : openingStays ? `${id}-opening-stays` : undefined
          "
        />
        <p v-if="openingStays" :id="`${id}-opening-stays`" class="hint">
          {{ t.closing.openingStays }}
        </p>
        <p v-if="wrongOpening" :id="`${id}-opening-error`" class="field-error small">
          {{ errorText(error) }}
        </p>
      </div>
      <div v-if="what.of === 'activities'" class="field">
        <label :for="`${id}-day`"
          >{{ t.activity.day }} <span class="quiet optional">({{ t.entry.optional }})</span></label
        >
        <input :id="`${id}-day`" v-model="day" type="date" :aria-describedby="`${id}-day-hint`" />
        <p :id="`${id}-day-hint`" class="hint">{{ t.activity.dayHint }}</p>
      </div>
      <div v-if="what.item && !owed">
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
        <button
          v-if="unused"
          type="button"
          class="btn danger apart"
          :aria-disabled="busy"
          @click="remove"
        >
          {{ t.setting.delete }}
        </button>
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

.stack input:read-only:not([type='checkbox']) {
  background: var(--sunken);
  color: var(--ink-2);
}

h2 {
  overflow-wrap: anywhere;
}

.apart {
  margin-right: auto;
}
</style>
