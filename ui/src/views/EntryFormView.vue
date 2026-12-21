<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef, watch, watchEffect } from 'vue'
import { useRouter } from 'vue-router'

import { api, ApiError } from '../api'
import {
  eventsByYear,
  idOf,
  loadBooks,
  usePath,
  yearName,
  type Direction,
  type Entry,
  type Receipt,
} from '../books'
import LoadFailed from '../components/LoadFailed.vue'
import ReceiptField from '../components/ReceiptField.vue'
import { followFocus } from '../focus'
import { formatAmount, parseAmount, writeAmount } from '../money'
import { noteRecorded } from '../recorded'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { answered, useUnsaved } from '../unsaved'
import { useAction, useLoad } from '../useLoad'
import NotFoundView from './NotFoundView.vue'

/** Records an entry; or, with `wrongId`, what that one should have been. */
const { wrongId = '' } = defineProps<{ wrongId?: string }>()
const router = useRouter()
const treasurer = useOrganization()?.treasurer === true
const path = usePath()
const id = useId()
const { data: books, error: booksError, reload } = loadBooks()
const {
  data: wrong,
  error: wrongError,
  reload: reloadWrong,
} = useLoad(
  () => null,
  () => (wrongId === '' ? Promise.resolve(null) : api.get<Entry>(`${path}/entries/${wrongId}`)),
)
const failed = computed(() => booksError.value ?? wrongError.value)
/** Neither a reversal nor what is reversed is corrected. */
const correctable = computed(
  () => !wrong.value || (wrong.value.kind !== 'reversal' && !wrong.value.reversedBy),
)
const ready = computed(() => books.value !== undefined && wrong.value !== undefined)
followFocus(() => ready.value || !treasurer)

interface Part {
  key: number
  amount: string
  category: string
  event: string
}
let keys = 0
const part = (): Part => ({ key: ++keys, amount: '', category: '', event: '' })
interface Draft {
  kind: Direction
  day: string
  description: string
  party: string
  account: string
  noReceipt: string
  parts: Part[]
  receipts: Receipt[]
}
/** Of what is recorded, so that it is once however often one asks. */
const made = crypto.randomUUID()
const draft = ref<Draft>()
/** As it began, to tell whether anything is written. */
let began = ''
const written = ({ parts, ...rest }: Draft) =>
  JSON.stringify([rest, parts.map(({ amount, category, event }) => [amount, category, event])])

watch(
  ready,
  () => {
    if (!books.value || draft.value) return
    const from = wrong.value
    const open = books.value.accounts.filter(({ closed }) => !closed)
    draft.value = {
      kind: from?.kind === 'income' ? 'income' : 'expense',
      day: from?.day ?? books.value.today,
      description: from?.description ?? '',
      party: from?.party ?? '',
      account: from?.account ?? (open.length === 1 ? (open[0]?.id ?? '') : ''),
      noReceipt: from?.noReceipt ?? '',
      parts: from
        ? from.lines.map(({ category, event, amount }) => ({
            key: ++keys,
            amount: writeAmount(Math.abs(amount)),
            category,
            event: event ?? '',
          }))
        : [part()],
      receipts: from?.receipts ?? [],
    }
    began = written(draft.value)
  },
  { immediate: true },
)

const accounts = computed(() =>
  (books.value?.accounts ?? []).filter((each) => !each.closed || each.id === wrong.value?.account),
)
const categories = computed(() =>
  (books.value?.categories ?? []).filter(
    (each) =>
      each.kind === draft.value?.kind &&
      (!each.closed || wrong.value?.lines.some(({ category }) => category === each.id)),
  ),
)
const total = computed(() =>
  (draft.value?.parts ?? []).reduce((sum, { amount }) => sum + (parseAmount(amount) ?? 0), 0),
)

function choose(kind: Direction) {
  if (!draft.value || draft.value.kind === kind) return
  draft.value.kind = kind
  // They are of the other kind.
  for (const each of draft.value.parts) each.category = ''
}

const form = useTemplateRef<HTMLFormElement>('form')
const receiptField = useTemplateRef<InstanceType<typeof ReceiptField>>('receiptField')
const { busy, error, run } = useAction()
const code = computed(() => (error.value instanceof ApiError ? error.value.code : ''))
/** Whether it may be recorded, though the answer never came. */
const uncertain = computed(() => ['unreachable', 'timed_out', 'internal'].includes(code.value))
/** What is wrong with each field, by its name, once one has tried to save. */
const tried = ref(false)
const wrongs = computed<Partial<Record<string, string>>>(() => {
  const now = draft.value
  if (!tried.value || !now || !books.value) return {}
  const texts = t.entry.wrong
  const found: Partial<Record<string, string>> = {}
  for (const { key, amount, category } of now.parts) {
    if (!parseAmount(amount)) found[`amount-${String(key)}`] = texts.amount
    if (!category) found[`category-${String(key)}`] = texts.category
  }
  if (!now.day) found.day = texts.day
  else if (now.day < books.value.begins || now.day > books.value.today) {
    found.day = texts.dayRange(formatDay(books.value.begins))
  }
  if (!now.description.trim()) found.description = texts.description
  if (!now.account) found.account = texts.account
  if (now.kind === 'expense' && now.receipts.length === 0 && !now.noReceipt.trim()) {
    found.noReceipt = texts.noReceipt
  }
  return found
})
/** What a field is given for what is wrong with it. */
const checked = (name: string, hint?: string) => ({
  id: `${id}-${name}`,
  'aria-invalid': name in wrongs.value,
  'aria-describedby':
    [name in wrongs.value && `${id}-${name}-error`, hint].filter(Boolean).join(' ') || undefined,
})

async function addPart() {
  const added = part()
  draft.value?.parts.push(added)
  await nextTick()
  document.getElementById(`${id}-amount-${String(added.key)}`)?.focus()
}
async function removePart(removed: Part) {
  if (!draft.value) return
  draft.value.parts = draft.value.parts.filter((each) => each !== removed)
  await nextTick()
  form.value?.querySelector<HTMLElement>('[data-split]')?.focus()
}

/** While it is sent, rather than while it waits for receipts. */
const sending = ref(false)
/** Whether one chose to lose it, and with it what is being uploaded. */
let discarded = false
async function save() {
  if (busy.value) return
  discarded = false
  const outcome = { complete: false }
  const ok = await run(async () => {
    // A receipt that did not come is told of where it was chosen.
    if (!(await receiptField.value?.settled())) return
    await answered()
    if (discarded) return
    tried.value = true
    const now = draft.value
    if (!now || Object.keys(wrongs.value).length > 0) return
    const sent = written(now)
    const body = {
      id: made,
      kind: now.kind,
      day: now.day,
      description: now.description,
      party: now.party,
      noReceipt: now.noReceipt,
      account: now.account,
      lines: now.parts.map(({ amount, category, event }) => ({
        category,
        event: event || null,
        amount: parseAmount(amount),
      })),
      receipts: now.receipts.map((receipt) => receipt.id),
      corrects: wrongId || null,
    }
    sending.value = true
    try {
      const recorded = await api.post<{ id: string }>(`${path}/entries`, body)
      noteRecorded(recorded.id)
    } finally {
      sending.value = false
    }
    // What was written meanwhile is not in it, and is asked about.
    began = sent
    outcome.complete = true
  })
  if (outcome.complete) {
    await router.replace(`/entries/${made}`)
    return
  }
  await nextTick()
  const invalid = form.value?.querySelector<HTMLElement>('[aria-invalid="true"]')
  if (invalid) invalid.focus()
  // Which is above all that was written.
  else if (!ok) form.value?.querySelector('[role="alert"]')?.scrollIntoView({ block: 'center' })
}

function discard() {
  if (draft.value) began = written(draft.value)
  discarded = true
}
useUnsaved({
  changed: () =>
    draft.value !== undefined &&
    (written(draft.value) !== began || (!discarded && receiptField.value?.uploading() === true)),
  discard,
  saving: sending,
})

const title = computed(() =>
  books.value && wrong.value ? t.entry.correctTitle(idOf(books.value, wrong.value)) : t.newEntry,
)
watchEffect(() => {
  if (treasurer) document.title = `${title.value} - ${t.app}`
})
</script>

<template>
  <NotFoundView v-if="!treasurer || !correctable" />
  <LoadFailed
    v-else-if="!ready && failed"
    :error="failed"
    @retry="(void reload(), void reloadWrong())"
  />
  <main v-else-if="books && draft" id="main" class="page narrow stack" tabindex="-1">
    <h1>{{ title }}</h1>
    <p v-if="wrong" class="notice">{{ t.entry.correctText(idOf(books, wrong)) }}</p>
    <p v-if="accounts.length === 0 || books.categories.length === 0" class="notice">
      {{ t.start }} <RouterLink to="/settings">{{ t.toSettings }}</RouterLink>
    </p>
    <form ref="form" class="sheet stack" novalidate @submit.prevent="save">
      <p v-if="error" class="notice bad" role="alert">
        {{ uncertain ? t.entry.uncertain : errorText(error) }}
        <a v-if="code === 'already_recorded'" :href="`/entries/${made}`" @click.exact="discard">{{
          t.entry.seeRecorded
        }}</a>
      </p>
      <div class="tabs" role="group" :aria-label="t.entry.kind">
        <button
          v-for="kind in ['expense', 'income'] as const"
          :key="kind"
          type="button"
          :aria-pressed="draft.kind === kind"
          @click="choose(kind)"
        >
          {{ t.entry[kind] }}
        </button>
      </div>

      <ReceiptField ref="receiptField" v-model="draft.receipts" />
      <div v-if="draft.kind === 'expense' && draft.receipts.length === 0" class="field">
        <label :for="`${id}-noReceipt`">{{ t.entry.noReceipt }}</label>
        <p :id="`${id}-noReceipt-hint`" class="hint">{{ t.entry.noReceiptHint }}</p>
        <input
          v-model="draft.noReceipt"
          type="text"
          autocomplete="off"
          maxlength="200"
          v-bind="checked('noReceipt', `${id}-noReceipt-hint`)"
        />
        <p v-if="wrongs.noReceipt" :id="`${id}-noReceipt-error`" class="field-error small">
          {{ wrongs.noReceipt }}
        </p>
      </div>

      <div class="pair">
        <div class="field">
          <label :for="`${id}-day`">{{ t.entry.day }}</label>
          <input
            v-model="draft.day"
            type="date"
            :min="books.begins"
            :max="books.today"
            v-bind="checked('day', `${id}-day-hint`)"
          />
          <p v-if="wrongs.day" :id="`${id}-day-error`" class="field-error small">
            {{ wrongs.day }}
          </p>
          <p :id="`${id}-day-hint`" class="hint">{{ t.entry.dayHint }}</p>
        </div>
        <div class="field">
          <label :for="`${id}-account`">{{
            draft.kind === 'income' ? t.entry.paidInto : t.entry.paidFrom
          }}</label>
          <select v-model="draft.account" v-bind="checked('account')">
            <option value="" disabled>{{ t.entry.choose }}</option>
            <option v-for="each in accounts" :key="each.id" :value="each.id">
              {{ each.name }}
            </option>
          </select>
          <p v-if="wrongs.account" :id="`${id}-account-error`" class="field-error small">
            {{ wrongs.account }}
          </p>
        </div>
        <div class="field">
          <label :for="`${id}-description`">{{ t.entry.description }}</label>
          <input
            v-model="draft.description"
            type="text"
            autocomplete="off"
            maxlength="200"
            v-bind="checked('description')"
          />
          <p v-if="wrongs.description" :id="`${id}-description-error`" class="field-error small">
            {{ wrongs.description }}
          </p>
        </div>
        <div class="field">
          <label :for="`${id}-party`"
            >{{ draft.kind === 'income' ? t.entry.paidBy : t.entry.paidTo }}
            <span class="quiet optional">({{ t.entry.optional }})</span></label
          >
          <input
            :id="`${id}-party`"
            v-model="draft.party"
            type="text"
            autocomplete="off"
            maxlength="100"
          />
        </div>
      </div>

      <div class="stack parts">
        <component
          :is="draft.parts.length > 1 ? 'fieldset' : 'div'"
          v-for="(each, index) in draft.parts"
          :key="each.key"
          :class="{ part: draft.parts.length > 1 }"
        >
          <legend v-if="draft.parts.length > 1" class="sr-only">
            {{ t.entry.line(index + 1) }}
          </legend>
          <div class="three">
            <div class="field">
              <label :for="`${id}-amount-${each.key}`">{{ t.entry.amount }}</label>
              <input
                v-model="each.amount"
                type="text"
                inputmode="decimal"
                autocomplete="off"
                class="amount"
                v-bind="checked(`amount-${each.key}`)"
              />
              <p
                v-if="wrongs[`amount-${each.key}`]"
                :id="`${id}-amount-${each.key}-error`"
                class="field-error small"
              >
                {{ wrongs[`amount-${each.key}`] }}
              </p>
            </div>
            <div class="field">
              <label :for="`${id}-category-${each.key}`">{{ t.entry.category }}</label>
              <select v-model="each.category" v-bind="checked(`category-${each.key}`)">
                <option value="" disabled>{{ t.entry.choose }}</option>
                <option v-for="category in categories" :key="category.id" :value="category.id">
                  {{ category.name }}
                </option>
              </select>
              <p
                v-if="wrongs[`category-${each.key}`]"
                :id="`${id}-category-${each.key}-error`"
                class="field-error small"
              >
                {{ wrongs[`category-${each.key}`] }}
              </p>
            </div>
            <div class="field">
              <label :for="`${id}-event-${each.key}`">{{ t.entry.event }}</label>
              <select :id="`${id}-event-${each.key}`" v-model="each.event">
                <option value="">{{ t.entry.noEvent }}</option>
                <optgroup
                  v-for="group in eventsByYear(books)"
                  :key="group.year"
                  :label="yearName(books, group.year)"
                >
                  <option v-for="event in group.events" :key="event.id" :value="event.id">
                    {{ event.name }}
                  </option>
                </optgroup>
              </select>
            </div>
          </div>
          <div v-if="draft.parts.length > 1" class="remove">
            <button
              type="button"
              class="btn small"
              :aria-label="t.entry.removeLine(index + 1)"
              @click="removePart(each)"
            >
              {{ t.takeAway }}
            </button>
          </div>
        </component>
        <div class="row">
          <button type="button" class="btn small" data-split @click="addPart">
            {{ t.entry.split }}
          </button>
          <span v-if="draft.parts.length === 1" class="hint">{{ t.entry.splitHint }}</span>
          <strong v-else class="sum amount"
            >{{ t.entry.total }} {{ formatAmount(total) }} {{ t.kr }}</strong
          >
        </div>
      </div>

      <div class="row">
        <button type="submit" class="btn primary" :aria-disabled="busy">
          {{ wrong ? t.entry.saveCorrection : t.entry.save }}
        </button>
        <RouterLink :to="wrongId ? `/entries/${wrongId}` : '/entries'" class="btn">{{
          t.cancel
        }}</RouterLink>
      </div>
    </form>
  </main>
</template>

<style scoped>
.tabs {
  justify-self: start;
}

.pair,
.three {
  display: grid;
  gap: 20px 16px;
  align-items: start;
}

.pair {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}

.three {
  grid-template-columns: minmax(0, 2fr) minmax(0, 3fr) minmax(0, 3fr);
}

.parts {
  gap: 16px;
  padding-top: 24px;
  border-top: 1px solid var(--line);
}

.part {
  padding-bottom: 16px;
  border-bottom: 1px solid var(--line);
}

.optional {
  font-weight: 400;
}

.remove {
  margin-top: 10px;
}

.sum {
  margin-left: auto;
}

@media (max-width: 640px) {
  .pair,
  .three {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
