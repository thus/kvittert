<script setup lang="ts">
import { computed, nextTick, reactive, ref, shallowRef, useId, useTemplateRef, watch } from 'vue'

import { api } from '../api'
import {
  decode,
  guess,
  isExcel,
  lastDay,
  lineOf,
  NONE,
  readAmount,
  readLines,
  readParts,
  readRows,
  type Columns,
  type FilePart,
  type Guess,
  writeBankNumber,
} from '../bankFile'
import { numbered, usePath, type Account, type Books } from '../books'
import { formatAmount } from '../money'
import { errorText, formatDay, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'

/** Adds the transactions of a file, once one has seen what is read from it. */
const { books, file, accounts } = defineProps<{ books: Books; file: File; accounts: Account[] }>()
const emit = defineEmits<{ close: []; added: [told: () => string] }>()

const id = useId()
const path = `${usePath()}/bank`
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  emit('close')
})
/** Of an account that nothing is added to. */
const LEFT_OUT = 'left-out'
/** The account that is chosen for each part of the file, and the balance that is written for it. */
const choices = reactive<Record<string, string>>({})
const balances = reactive<Record<string, string>>({})
const tried = ref(false)
const form = useTemplateRef<HTMLFormElement>('form')

const rows = shallowRef<string[][]>()
const excel = ref(false)
const guessed = ref<Guess>()
void run(async () => {
  const bytes = await file.arrayBuffer()
  excel.value = isExcel(bytes)
  if (excel.value) return
  rows.value = readRows(decode(bytes))
  guessed.value = guess(rows.value)
  await nextTick()
  form.value?.querySelector('select')?.focus()
})

const SHOWN = 5
const COLUMNS: readonly (keyof Columns)[] = ['day', 'description', 'amount', 'out', 'in', 'account']
const read = computed(() =>
  rows.value && guessed.value ? readLines(rows.value, guessed.value) : { lines: [], unread: [] },
)
/** What the file has of each account. */
const found = computed(() =>
  rows.value && guessed.value
    ? readParts(rows.value, guessed.value.skip, read.value.lines)
    : { parts: [], several: false, mixed: false, apart: false },
)
const several = computed(() => found.value.several)
/** The account a part is of, by its number, or as there is only one it can be. */
function likely({ number }: FilePart): string {
  const known = accounts.find((each) => number && each.bankNumber === number)
  if (known || several.value) return known?.id ?? ''
  const open = accounts.filter((each) => !number || !each.bankNumber)
  const banks = open.filter(({ kind }) => kind === 'bank')
  return (banks.length === 1 ? banks[0]?.id : open.length === 1 ? open[0]?.id : '') ?? ''
}
/** Each part, with what is chosen and written for it, and what is wrong with that. */
const parts = computed(() =>
  found.value.parts.map((part) => {
    const key = part.number ?? ''
    const account = choices[key] ?? likely(part)
    const chosen = accounts.find((each) => each.id === account)
    const learns = chosen && !chosen.bankNumber && ['bank', 'savings'].includes(chosen.kind)
    const hint = part.number
      ? [
          !several.value && t.banking.fileOf(writeBankNumber(part.number)),
          learns && t.banking.remembers,
        ]
      : []
    const day = lastDay(part.lines.filter((line) => line.day <= books.today))
    const asks = !part.balance && day >= books.begins
    const written = asks ? (balances[key] ?? '').trim() : ''
    return {
      ...part,
      key,
      account,
      kept: account !== LEFT_OUT,
      hint: hint.filter(Boolean).join(' '),
      day,
      // The file tells better, and one of a day that is not in the accounts is not kept.
      asks,
      written: written === '' ? undefined : readAmount(written),
      wrongBalance: written !== '' && readAmount(written) === undefined,
    }
  }),
)
const kept = computed(() => parts.value.filter((part) => part.kept))
function wrongAccount({ account }: { account: string }): string | undefined {
  if (!tried.value || account === LEFT_OUT) return undefined
  if (!account) return t.entry.wrong.account
  return kept.value.filter((each) => each.account === account).length > 1
    ? t.banking.twice
    : undefined
}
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
  tried.value = true
  if (kept.value.length === 0) return
  if (kept.value.some((part) => wrongAccount(part) !== undefined || part.wrongBalance)) {
    await nextTick()
    form.value?.querySelector<HTMLElement>('[aria-invalid=true]')?.focus()
    return
  }
  let say: (() => string) | undefined
  const ok = await run(async () => {
    const { added, known, early, later } = await api.post<
      Record<'added' | 'known' | 'early' | 'later', number>
    >(path, {
      file: lineOf(file.name, 200),
      accounts: kept.value.map(({ account, number, balance, written, day, lines }) => ({
        account,
        number: number ?? null,
        balance: balance ?? (written === undefined ? null : { day, amount: written }),
        written: balance === undefined,
        lines: lines.map(({ day, description, amount }) => ({ day, description, amount })),
      })),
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
    <form ref="form" class="stack" novalidate @submit.prevent="add">
      <h2 :id="`${id}-heading`">{{ file.name }}</h2>
      <p v-if="error" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <p v-if="excel" class="notice bad" role="alert">{{ t.banking.isExcel }}</p>
      <template v-else-if="guessed">
        <section v-for="(part, index) in parts" :key="part.key" class="stack part">
          <div class="field">
            <label :for="`${id}-${index}-account`">{{
              several && part.number
                ? t.banking.accountOf(writeBankNumber(part.number), part.name)
                : t.banking.account
            }}</label>
            <select
              :id="`${id}-${index}-account`"
              :value="part.account"
              :aria-invalid="wrongAccount(part) !== undefined"
              :aria-describedby="
                [
                  wrongAccount(part) && `${id}-${index}-account-error`,
                  part.hint && `${id}-${index}-account-hint`,
                ]
                  .filter(Boolean)
                  .join(' ') || undefined
              "
              @change="choices[part.key] = ($event.target as HTMLSelectElement).value"
            >
              <option value="" disabled>{{ t.entry.choose }}</option>
              <option v-for="each in accounts" :key="each.id" :value="each.id">
                {{ numbered(each) }}
              </option>
              <option v-if="several" :value="LEFT_OUT">{{ t.banking.leaveOut }}</option>
            </select>
            <p
              v-if="wrongAccount(part)"
              :id="`${id}-${index}-account-error`"
              class="field-error small"
            >
              {{ wrongAccount(part) }}
            </p>
            <p v-if="part.hint" :id="`${id}-${index}-account-hint`" class="hint">{{ part.hint }}</p>
          </div>
          <template v-if="part.kept">
            <div class="stack tight">
              <p class="label">{{ t.banking.lines(part.lines.length) }}</p>
              <table class="table small">
                <tbody>
                  <tr v-for="(line, at) in part.lines.slice(0, SHOWN)" :key="at">
                    <td class="day">{{ formatDay(line.day) }}</td>
                    <th scope="row">{{ line.description }}</th>
                    <td class="amount">{{ formatAmount(line.amount) }}</td>
                  </tr>
                </tbody>
              </table>
              <p v-if="part.lines.length > SHOWN" class="hint">
                {{ t.banking.more(part.lines.length - SHOWN) }}
              </p>
            </div>
            <div v-if="part.asks" class="field">
              <label :for="`${id}-${index}-balance`"
                >{{ t.banking.balance(formatDay(part.day)) }}
                <span class="quiet optional">({{ t.entry.optional }})</span></label
              >
              <input
                :id="`${id}-${index}-balance`"
                v-model="balances[part.key]"
                type="text"
                inputmode="decimal"
                autocomplete="off"
                :aria-invalid="tried && part.wrongBalance"
                :aria-describedby="`${id}-${index}-balance-hint`"
              />
              <p
                :id="`${id}-${index}-balance-hint`"
                :class="tried && part.wrongBalance ? 'field-error small' : 'hint'"
              >
                {{ tried && part.wrongBalance ? t.errors.not_an_amount : t.banking.balanceHint }}
              </p>
            </div>
          </template>
        </section>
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
            <p v-if="found.mixed" class="notice bad">{{ t.banking.mixed }}</p>
            <p v-if="found.apart" class="notice bad">{{ t.banking.apart }}</p>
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
        <button v-if="kept.length > 0" type="submit" class="btn primary" :aria-disabled="busy">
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

.optional {
  font-weight: 400;
}

.part {
  gap: 12px;
}

.part + .part {
  padding-top: 20px;
  border-top: 1px solid var(--line);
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
  width: 116px;
  white-space: nowrap;
}

.unread {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
