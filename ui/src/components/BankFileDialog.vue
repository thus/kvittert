<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, useId, useTemplateRef, watch } from 'vue'

import { api } from '../api'
import {
  decode,
  guess,
  isExcel,
  lineOf,
  NONE,
  readAccount,
  readLines,
  readRows,
  type Columns,
  type Guess,
  writeBankNumber,
} from '../bankFile'
import { numbered, usePath, type Account, type Books } from '../books'
import { formatAmount } from '../money'
import { errorText, formatDay, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Adds the transactions of a file, once one has seen what is read from it. */
const { file, accounts } = defineProps<{ books: Books; file: File; accounts: Account[] }>()
const emit = defineEmits<{ close: []; added: [told: () => string] }>()

const id = useId()
const path = `${usePath()}/bank`
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  emit('close')
})
const banks = accounts.filter(({ kind }) => kind === 'bank')
const account = ref(
  (banks.length === 1 ? banks[0]?.id : accounts.length === 1 ? accounts[0]?.id : '') ?? '',
)
const missing = ref(false)
const accountField = useTemplateRef<HTMLSelectElement>('accountField')

const rows = shallowRef<string[][]>()
const excel = ref(false)
const guessed = ref<Guess>()
void run(async () => {
  const bytes = await file.arrayBuffer()
  excel.value = isExcel(bytes)
  if (excel.value) return
  rows.value = readRows(decode(bytes))
  guessed.value = guess(rows.value)
  const { number } = told.value
  account.value = accounts.find((each) => number && each.bankNumber === number)?.id ?? account.value
  await nextTick()
  accountField.value?.focus()
})

const SHOWN = 5
const COLUMNS: readonly (keyof Columns)[] = ['day', 'description', 'amount', 'out', 'in']
const read = computed(() =>
  rows.value && guessed.value ? readLines(rows.value, guessed.value) : { lines: [], unread: [] },
)
/** What the file has of its account. */
const told = computed(() =>
  rows.value && guessed.value ? readAccount(rows.value, guessed.value.skip, read.value.lines) : {},
)
const chosen = computed(() => accounts.find((each) => each.id === account.value))
/** What each column is called, by the row above the first transaction. */
const names = computed(() => {
  const width = Math.max(0, ...(rows.value ?? []).slice(0, 50).map((row) => row.length))
  const head = rows.value?.[(guessed.value?.skip ?? 0) - 1] ?? []
  return Array.from({ length: width }, (_, at) => head[at] ?? '')
})
// One amount, or what went out and in by itself, but not both.
watch(
  () => guessed.value?.columns.amount,
  (now) => {
    const columns = guessed.value?.columns
    if (columns && now !== NONE) columns.out = columns.in = NONE
  },
)
watch(
  () => [guessed.value?.columns.out, guessed.value?.columns.in],
  (now) => {
    const columns = guessed.value?.columns
    if (columns && now.some((each) => each !== undefined && each !== NONE)) columns.amount = NONE
  },
)

async function add() {
  missing.value = !account.value
  if (missing.value) accountField.value?.focus()
  if (missing.value || read.value.lines.length === 0) return
  let say: (() => string) | undefined
  const ok = await run(async () => {
    const { added, known, early, later } = await api.post<
      Record<'added' | 'known' | 'early' | 'later', number>
    >(path, {
      account: account.value,
      file: lineOf(file.name, 200),
      lines: read.value.lines,
      number: told.value.number ?? null,
      balance: told.value.balance ?? null,
    })
    say = () => t.banking.added(added, known, early, later)
  })
  if (ok && say) {
    emit('added', say)
    close()
  }
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form class="stack" novalidate @submit.prevent="add">
      <h2 :id="`${id}-heading`">{{ file.name }}</h2>
      <p v-if="error" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <p v-if="excel" class="notice bad" role="alert">{{ t.banking.isExcel }}</p>
      <template v-else-if="guessed">
        <div class="field">
          <label :for="`${id}-account`">{{ t.banking.account }}</label>
          <select
            :id="`${id}-account`"
            ref="accountField"
            v-model="account"
            :aria-invalid="missing && !account"
            :aria-describedby="
              [missing && !account && `${id}-account-error`, told.number && `${id}-account-hint`]
                .filter(Boolean)
                .join(' ') || undefined
            "
          >
            <option value="" disabled>{{ t.entry.choose }}</option>
            <option v-for="each in accounts" :key="each.id" :value="each.id">
              {{ numbered(each) }}
            </option>
          </select>
          <p v-if="missing && !account" :id="`${id}-account-error`" class="field-error small">
            {{ t.entry.wrong.account }}
          </p>
          <p v-if="told.number" :id="`${id}-account-hint`" class="hint">
            {{ t.banking.fileOf(writeBankNumber(told.number)) }}
            {{
              chosen && !chosen.bankNumber && ['bank', 'savings'].includes(chosen.kind)
                ? t.banking.remembers
                : ''
            }}
          </p>
        </div>
        <fieldset>
          <legend class="label">{{ t.banking.columns }}</legend>
          <p class="hint">{{ t.banking.columnsHint }}</p>
          <div class="columns">
            <div v-for="column in COLUMNS" :key="column" class="field">
              <label :for="`${id}-${column}`" class="small">{{ t.banking.column[column] }}</label>
              <select :id="`${id}-${column}`" v-model="guessed.columns[column]">
                <option :value="NONE">{{ t.banking.noColumn }}</option>
                <option v-for="(name, at) in names" :key="at" :value="at">
                  {{ t.banking.columnName(at + 1, name) }}
                </option>
              </select>
            </div>
          </div>
        </fieldset>
        <div class="stack tight" role="status">
          <p v-if="read.lines.length === 0" class="notice bad">{{ t.banking.noneFound }}</p>
          <template v-else>
            <p class="label">{{ t.banking.found(read.lines.length) }}</p>
            <table class="table small">
              <tbody>
                <tr v-for="(line, at) in read.lines.slice(0, SHOWN)" :key="at">
                  <td class="day">{{ formatDay(line.day) }}</td>
                  <th scope="row">{{ line.description }}</th>
                  <td class="amount">{{ formatAmount(line.amount) }}</td>
                </tr>
              </tbody>
            </table>
            <p v-if="read.lines.length > SHOWN" class="hint">
              {{ t.banking.more(read.lines.length - SHOWN) }}
            </p>
          </template>
          <div v-if="read.lines.length > 0 && read.unread.length > 0" class="small quiet">
            <p>{{ t.banking.unread(read.unread.length) }}</p>
            <p v-for="(row, at) in read.unread.slice(0, 3)" :key="at" class="unread">
              {{ row.filter(Boolean).join(' · ') }}
            </p>
          </div>
        </div>
      </template>
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="close">
          {{ t.cancel }}
        </button>
        <button
          v-if="read.lines.length > 0"
          type="submit"
          class="btn primary"
          :aria-disabled="busy"
        >
          {{ t.banking.add }}
        </button>
      </div>
    </form>
  </dialog>
</template>

<style scoped>
.stack {
  gap: 20px;
}

form {
  padding: 24px;
  overflow: auto;
}

.stack.tight {
  gap: 8px;
}

h2 {
  overflow-wrap: anywhere;
}

.columns {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: 12px;
  margin-top: 8px;
}

.table :is(th, td) {
  padding: 6px 8px;
}

.table :is(th, td):first-child {
  padding-left: 0;
}

.table :is(th, td):last-child {
  padding-right: 0;
}

.day {
  white-space: nowrap;
}

.unread {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
