<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef, watch, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { api, ApiError } from '../api'
import {
  idOf,
  loadBooks,
  moneyIn,
  nameIn,
  openDay,
  NEW_KINDS,
  numbered,
  usePath,
  wordingOf,
  type Entry,
  type NewKind,
  type Receipt,
} from '../books'
import LoadFailed from '../components/LoadFailed.vue'
import ReceiptField from '../components/ReceiptField.vue'
import SelectOrNew from '../components/SelectOrNew.vue'
import { followFocus } from '../focus'
import { otherAccount, type BankLine } from '../matching'
import { formatAmount, parseAmount, writeAmount } from '../money'
import { noteRecorded } from '../recorded'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { answered, useUnsaved } from '../unsaved'
import { useAction, useLoad } from '../useLoad'
import NotFoundView from './NotFoundView.vue'

/**
 * Records an entry; or, with `wrongId`, what that one should have been, unless only its wording is
 * changed. The address can say of what
 * `kind`, for which `activity`, and which transaction of the bank (`line`) it is.
 */
const { wrongId = '' } = defineProps<{ wrongId?: string }>()
const router = useRouter()
const route = useRoute()
const asked = (name: string) => {
  const value = route.query[name]
  return typeof value === 'string' ? value : ''
}
const lineId = asked('line')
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
/** The transaction it is to record. */
const {
  data: line,
  error: lineError,
  reload: reloadLine,
} = useLoad(
  () => null,
  async () => {
    if (lineId === '') return null
    const { lines } = await api.get<{ lines: BankLine[] }>(`${path}/bank`)
    // One that is recorded meanwhile is not recorded again.
    return lines.find((each) => each.id === lineId && !each.entry && !each.skipped) ?? null
  },
)
/** Those there are, for what is usual: the form does without if they do not come. */
const { data: entries, error: entriesError } = useLoad(
  () => null,
  () => api.get<Entry[]>(`${path}/entries`),
)
const failed = computed(() => booksError.value ?? wrongError.value ?? lineError.value)
/** Neither a reversal, a payment, what is reversed nor what is of a closed year is corrected. */
const correctable = computed(
  () =>
    !wrong.value ||
    (NEW_KINDS.some((kind) => kind === wrong.value?.kind) &&
      !wrong.value.reversedBy &&
      !(books.value && wrong.value.day < books.value.open)),
)
const ready = computed(
  () =>
    books.value !== undefined &&
    wrong.value !== undefined &&
    line.value !== undefined &&
    (entries.value !== undefined || entriesError.value !== undefined),
)
followFocus(() => ready.value || !treasurer)

interface Part {
  key: number
  amount: string
  category: string
  activity: string
}
let keys = 0
const part = (amount = ''): Part => ({
  key: ++keys,
  amount,
  category: '',
  // One that is deleted meanwhile is none.
  activity: books.value?.activities.find((each) => each.id === asked('activity'))?.id ?? '',
})
interface Draft {
  kind: NewKind
  day: string
  description: string
  party: string
  account: string
  /** Of a transfer. */
  to: string
  arrived: string
  /** Whether there is no receipt, and why. */
  lacks: boolean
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
  JSON.stringify([
    rest,
    parts.map(({ amount, category, activity }) => [amount, category, activity]),
  ])

/** All but the wording: with the same, what is corrected needs no other entry. */
const figures = (of: Draft) =>
  JSON.stringify([
    [of.kind, of.day, of.account],
    of.kind === 'transfer' && [of.to, parseAmount(of.arrived)],
    of.parts.map(({ amount, category, activity }) => [parseAmount(amount), category, activity]),
    of.receipts.map((receipt) => receipt.id),
  ])
const figuresWere = ref('')
/** Whether another entry was sent, and may be recorded though the answer never came. */
const maybeMade = ref(false)
const onlyWording = computed(
  () =>
    !maybeMade.value &&
    !!wrong.value &&
    !!draft.value &&
    figures(draft.value) === figuresWere.value,
)

const byLatest = computed(() => [...(entries.value ?? [])].sort((a, b) => b.number - a.number))
/** The accounts that one of `kind` was of the last time, if money can still be there. */
function usual(kind: NewKind): { account: string; to: string } {
  const open = (books.value ? moneyIn(books.value) : []).filter(({ closed }) => !closed)
  const only = open.length === 1 ? (open[0]?.id ?? '') : ''
  // What is bought is paid from the same, whoever paid first.
  const alike = ['outlay', 'expense'].includes(kind) ? ['outlay', 'expense'] : [kind]
  const last = byLatest.value.find((each) => alike.includes(each.kind) && !each.reversedBy)
  const still = (id: string | null | undefined) =>
    open.some((each) => each.id === id) ? (id ?? '') : ''
  return {
    account: still(last?.payFrom ?? last?.account) || only,
    to: kind === 'transfer' ? still(last?.to) : '',
  }
}
/** Who outlays, purchases or income were of before, the latest first. */
const parties = computed(() => [
  ...new Set(
    byLatest.value.flatMap(({ kind, party }) =>
      kind === draft.value?.kind && party ? [party] : [],
    ),
  ),
])

watch(
  ready,
  () => {
    if (!books.value || draft.value) return
    const from = wrong.value
    const bank = line.value
    const kinds = kindsFor(bank)
    const other = bank ? otherAccount(books.value, bank)?.id : undefined
    const kind = NEW_KINDS.find(
      (each) => each === (from?.kind ?? (other ? 'transfer' : asked('kind'))),
    )
    const amount = bank ? writeAmount(Math.abs(bank.amount)) : ''
    const begins = kind && kinds.includes(kind) ? kind : (kinds[0] ?? 'expense')
    const before = from || bank ? undefined : usual(begins)
    draft.value = {
      kind: begins,
      day: from?.day ?? (bank ? openDay(books.value, bank.day) : books.value.today),
      description: from?.description ?? bank?.description.slice(0, 200) ?? '',
      party: from?.party ?? '',
      account: from?.payFrom ?? from?.account ?? bank?.account ?? before?.account ?? '',
      to: from?.to ?? before?.to ?? '',
      arrived: from?.to ? writeAmount(Math.abs(from.total)) : '',
      lacks: !!from?.noReceipt,
      noReceipt: from?.noReceipt ?? '',
      parts: from
        ? from.lines.map(({ category, activity, amount }) => ({
            key: ++keys,
            amount: writeAmount(Math.abs(amount)),
            category,
            activity: activity ?? '',
          }))
        : [part(amount)],
      receipts: from?.receipts ?? [],
    }
    if (!from && draft.value.kind === 'transfer') toTransfer(draft.value)
    began = written(draft.value)
    figuresWere.value = figures(draft.value)
  },
  { immediate: true },
)

/** Those that what comes in or goes out by the bank can be: an outlay is neither. */
function kindsFor(bank: BankLine | null | undefined): readonly NewKind[] {
  if (!bank) return NEW_KINDS
  return bank.amount > 0 ? ['income', 'transfer'] : ['expense', 'transfer']
}
const accounts = computed(() => {
  const from = wrong.value
  return (books.value ? moneyIn(books.value) : []).filter(
    ({ id, closed }) => !closed || [from?.account, from?.payFrom, from?.to].includes(id),
  )
})
const activities = computed(() =>
  (books.value?.activities ?? []).filter(
    ({ id, closed }) => !closed || draft.value?.parts.some(({ activity }) => activity === id),
  ),
)
/** What kind of category it is of. */
const direction = computed(() => (draft.value?.kind === 'income' ? 'income' : 'expense'))
const categories = computed(() =>
  (books.value?.categories ?? []).filter(
    (each) =>
      each.kind === direction.value &&
      (!each.closed || draft.value?.parts.some(({ category }) => category === each.id)),
  ),
)
const sumOf = (parts: Part[]) =>
  parts.reduce((sum, { amount }) => sum + (parseAmount(amount) ?? 0), 0)
const total = computed(() => sumOf(draft.value?.parts ?? []))

/** The parts of a transfer, which are what it costs, while it is something else; or the other way. */
let others: Part[] = []
function toTransfer(now: Draft) {
  ;[now.parts, others] = [others, now.parts]
  const [only, ...rest] = others
  if (only && rest.length === 0) now.arrived = only.amount
  else if (sumOf(others) > 0) now.arrived = writeAmount(sumOf(others))
  const other = (books.value && line.value && otherAccount(books.value, line.value)?.id) ?? ''
  if (line.value && line.value.amount > 0) {
    now.to = line.value.account
    now.account = other
  } else if (other) now.to = other
}
function fromTransfer(now: Draft) {
  ;[now.parts, others] = [others, now.parts]
  const [only, ...rest] = now.parts
  if (!only) now.parts = [part(now.arrived)]
  else if (rest.length === 0) only.amount = now.arrived
  if (line.value) now.account = line.value.account
}
function choose(kind: NewKind) {
  const now = draft.value
  if (!now || now.kind === kind) return
  const before = now.kind
  now.kind = kind
  if (kind === 'transfer') toTransfer(now)
  else if (before === 'transfer') fromTransfer(now)
  // Unless one has chosen another.
  if (!line.value && !wrong.value && ['', usual(before).account].includes(now.account)) {
    now.account = usual(kind).account
    if (kind === 'transfer' && !now.to) now.to = usual(kind).to
  }
  for (const each of now.parts) {
    if (!categories.value.some(({ id }) => id === each.category)) each.category = ''
  }
}
const transfers = computed(() => draft.value?.kind === 'transfer')
const buys = computed(() => draft.value?.kind === 'outlay' || draft.value?.kind === 'expense')
/** How many parts there must be. */
const fewest = computed(() => (transfers.value ? 0 : 1))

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
  else if (now.day < books.value.open || now.day > books.value.today) {
    found.day = texts.dayRange(formatDay(books.value.open))
  }
  if (!transfers.value && !now.description.trim()) found.description = texts.description
  if (!now.account) found.account = texts.account
  if (now.kind === 'outlay' && !now.party.trim()) found.party = texts.party
  if (transfers.value) {
    if (!now.to) found.to = texts.account
    else if (now.to === now.account) found.to = texts.sameAccount
    if (!parseAmount(now.arrived)) found.arrived = texts.amount
  }
  if (buys.value && now.receipts.length === 0) {
    if (!now.lacks) found.receipt = texts.receipt
    else if (!now.noReceipt.trim()) found.noReceipt = texts.noReceipt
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
/** What a transfer is, if one writes nothing. */
const transferText = (now: Draft) => {
  const name = (id: string) => nameIn(books.value?.accounts ?? [], id)
  return t.entry.transferText(name(now.account), name(now.to))
}
async function save() {
  if (busy.value) return
  discarded = false
  const outcome = { complete: false }
  /** Which entry it then is. */
  const shown = { id: made as string }
  const ok = await run(async () => {
    // A receipt that did not come is told of where it was chosen.
    if (!(await receiptField.value?.settled())) return
    await answered()
    if (discarded) return
    tried.value = true
    const now = draft.value
    if (!now || Object.keys(wrongs.value).length > 0) return
    const sent = written(now)
    const wording = {
      description: now.description.trim() || transferText(now),
      party: transfers.value ? null : now.party,
      noReceipt: now.lacks ? now.noReceipt : '',
    }
    const body = {
      ...wording,
      id: made,
      kind: now.kind,
      day: now.day,
      account: now.account,
      to: transfers.value ? now.to : null,
      amount: transfers.value ? parseAmount(now.arrived) : null,
      lines: now.parts.map(({ amount, category, activity }) => ({
        category,
        activity: activity || null,
        amount: parseAmount(amount),
      })),
      receipts: now.receipts.map((receipt) => receipt.id),
      corrects: wrongId || null,
      bankLine: line.value?.id ?? null,
    }
    sending.value = true
    try {
      if (wrong.value && onlyWording.value) {
        shown.id = wrongId
        const was = wordingOf(wrong.value)
        await api.put(`${path}/entries/${wrongId}/wording`, { ...wording, was })
      } else {
        shown.id = made
        maybeMade.value = true
        const recorded = await api.post<{ id: string }>(`${path}/entries`, body)
        noteRecorded(recorded.id)
      }
    } catch (thrown) {
      // Refused, so that there is none.
      if (thrown instanceof ApiError && thrown.status > 0 && thrown.status < 500) {
        maybeMade.value = thrown.code === 'already_recorded'
      }
      throw thrown
    } finally {
      sending.value = false
    }
    // What was written meanwhile is not in it, and is asked about.
    began = sent
    outcome.complete = true
  })
  if (outcome.complete) {
    await answered()
    // Back to the rest of those from the bank.
    await router.replace(line.value ? '/bank' : `/entries/${shown.id}`)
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
  books.value && wrong.value
    ? t.entry.correctTitle(idOf(books.value, wrong.value))
    : draft.value?.kind === 'outlay'
      ? t.newOutlay
      : t.newEntry,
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
    @retry="(void reload(), void reloadWrong(), void reloadLine())"
  />
  <main v-else-if="ready && lineId && !line" id="main" class="page narrow stack" tabindex="-1">
    <h1>{{ t.newEntry }}</h1>
    <p class="notice">
      {{ t.errors.already_linked }} <RouterLink to="/bank">{{ t.bank }}</RouterLink>
    </p>
  </main>
  <main v-else-if="books && draft" id="main" class="page narrow stack" tabindex="-1">
    <h1>{{ title }}</h1>
    <p v-if="wrong" class="notice">{{ t.entry.correctText(idOf(books, wrong)) }}</p>
    <p v-if="line" class="notice">{{ t.entry.fromBank(line.description) }}</p>
    <p v-if="accounts.length === 0 || books.categories.length === 0" class="notice">
      {{ t.start }} <RouterLink to="/settings">{{ t.toSettings }}</RouterLink>
    </p>
    <form ref="form" class="sheet stack" novalidate @submit.prevent="save">
      <p v-if="error" class="notice bad" role="alert">
        {{ uncertain && maybeMade ? t.entry.uncertain : errorText(error) }}
        <a
          v-if="code === 'already_recorded'"
          :href="router.resolve(`/entries/${made}`).href"
          @click.exact="discard"
          >{{ t.entry.seeRecorded }}</a
        >
      </p>
      <div class="kinds">
        <div class="tabs" role="group" :aria-label="t.entry.kind" :aria-describedby="`${id}-kind`">
          <button
            v-for="kind in kindsFor(line)"
            :key="kind"
            type="button"
            :aria-pressed="draft.kind === kind"
            @click="choose(kind)"
          >
            {{ t.entry.kinds[kind] }}
          </button>
        </div>
        <p :id="`${id}-kind`" class="hint">{{ t.entry.kindHints[draft.kind] }}</p>
      </div>

      <div class="receipts">
        <ReceiptField ref="receiptField" v-model="draft.receipts" :brief="transfers" />
        <template v-if="buys && draft.receipts.length === 0">
          <label class="check lacks">
            <input v-model="draft.lacks" type="checkbox" v-bind="checked('receipt')" />
            {{ t.entry.lacksReceipt }}
          </label>
          <p v-if="wrongs.receipt" :id="`${id}-receipt-error`" class="field-error small">
            {{ wrongs.receipt }}
          </p>
          <div v-if="draft.lacks" class="field">
            <label :for="`${id}-noReceipt`">{{ t.entry.noReceipt }}</label>
            <input
              v-model="draft.noReceipt"
              type="text"
              autocomplete="off"
              maxlength="200"
              v-bind="checked('noReceipt')"
            />
            <p v-if="wrongs.noReceipt" :id="`${id}-noReceipt-error`" class="field-error small">
              {{ wrongs.noReceipt }}
            </p>
          </div>
        </template>
      </div>

      <div class="pair">
        <div class="field">
          <label :for="`${id}-day`">{{ t.entry.day }}</label>
          <input
            v-model="draft.day"
            type="date"
            :min="books.open"
            :max="books.today"
            v-bind="checked('day', `${id}-day-hint`)"
          />
          <p v-if="wrongs.day" :id="`${id}-day-error`" class="field-error small">
            {{ wrongs.day }}
          </p>
          <p :id="`${id}-day-hint`" class="hint">
            {{
              line && line.day < books.open
                ? t.closing.bankDay(formatDay(line.day))
                : t.entry.dayHints[draft.kind]
            }}
          </p>
        </div>
        <div class="field">
          <label :for="`${id}-account`">{{
            draft.kind === 'income'
              ? t.entry.paidInto
              : draft.kind === 'outlay'
                ? t.entry.payFrom
                : t.entry.paidFrom
          }}</label>
          <select v-model="draft.account" v-bind="checked('account')">
            <option value="" disabled>{{ t.entry.choose }}</option>
            <option v-for="each in accounts" :key="each.id" :value="each.id">
              {{ numbered(each) }}
            </option>
          </select>
          <p v-if="wrongs.account" :id="`${id}-account-error`" class="field-error small">
            {{ wrongs.account }}
          </p>
        </div>
        <template v-if="transfers">
          <div class="field">
            <label :for="`${id}-arrived`">{{ t.entry.arrived }}</label>
            <input
              v-model="draft.arrived"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="amount"
              v-bind="checked('arrived')"
            />
            <p v-if="wrongs.arrived" :id="`${id}-arrived-error`" class="field-error small">
              {{ wrongs.arrived }}
            </p>
          </div>
          <div class="field">
            <label :for="`${id}-to`">{{ t.entry.paidInto }}</label>
            <select v-model="draft.to" v-bind="checked('to')">
              <option value="" disabled>{{ t.entry.choose }}</option>
              <option v-for="each in accounts" :key="each.id" :value="each.id">
                {{ numbered(each) }}
              </option>
            </select>
            <p v-if="wrongs.to" :id="`${id}-to-error`" class="field-error small">
              {{ wrongs.to }}
            </p>
          </div>
        </template>
        <div class="field">
          <label :for="`${id}-description`"
            >{{ t.entry.description }}
            <span v-if="transfers" class="quiet optional">({{ t.entry.optional }})</span></label
          >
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
        <div v-if="!transfers" class="field">
          <label :for="`${id}-party`"
            ><template v-if="draft.kind === 'outlay'">{{ t.entry.outlayBy }}</template
            ><template v-else
              >{{ draft.kind === 'income' ? t.entry.paidBy : t.entry.paidTo }}
              <span class="quiet optional">({{ t.entry.optional }})</span></template
            ></label
          >
          <input
            v-model="draft.party"
            type="text"
            autocomplete="off"
            maxlength="100"
            :list="`${id}-parties`"
            v-bind="checked('party')"
          />
          <datalist :id="`${id}-parties`">
            <option v-for="party in parties" :key="party" :value="party" />
          </datalist>
          <p v-if="wrongs.party" :id="`${id}-party-error`" class="field-error small">
            {{ wrongs.party }}
          </p>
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
              <SelectOrNew
                v-model="each.category"
                :kinds="[{ of: 'categories', kind: direction }]"
                v-bind="checked(`category-${each.key}`)"
              >
                <option value="" disabled>{{ t.entry.choose }}</option>
                <option v-for="category in categories" :key="category.id" :value="category.id">
                  {{ numbered(category) }}
                </option>
              </SelectOrNew>
              <p
                v-if="wrongs[`category-${each.key}`]"
                :id="`${id}-category-${each.key}-error`"
                class="field-error small"
              >
                {{ wrongs[`category-${each.key}`] }}
              </p>
            </div>
            <div class="field">
              <label :for="`${id}-activity-${each.key}`">{{ t.entry.activity }}</label>
              <SelectOrNew
                :id="`${id}-activity-${each.key}`"
                v-model="each.activity"
                :kinds="[{ of: 'activities' }]"
              >
                <option value="">{{ t.entry.noActivity }}</option>
                <option v-for="activity in activities" :key="activity.id" :value="activity.id">
                  {{ activity.name }}{{ activity.day ? ` (${formatDay(activity.day)})` : '' }}
                </option>
              </SelectOrNew>
            </div>
          </div>
          <div v-if="draft.parts.length > fewest" class="remove">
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
            {{ transfers && draft.parts.length === 0 ? t.entry.addFee : t.entry.split }}
          </button>
          <span v-if="draft.parts.length <= 1" class="hint">{{
            draft.parts.length === 1 ? t.entry.splitHint : t.entry.feeHint
          }}</span>
          <strong v-else class="sum amount"
            >{{ t.entry.total }} {{ formatAmount(total) }} {{ t.kr }}</strong
          >
        </div>
      </div>

      <div class="row">
        <button type="submit" class="btn primary" :aria-disabled="busy">
          {{ wrong ? t.entry.saveCorrection : t.entry.save }}
        </button>
        <RouterLink
          :to="wrongId ? `/entries/${wrongId}` : line ? '/bank' : '/entries'"
          class="btn"
          >{{ t.cancel }}</RouterLink
        >
      </div>
    </form>
  </main>
</template>

<style scoped>
.kinds {
  display: grid;
  gap: 8px;
  justify-items: start;
}

.receipts {
  display: grid;
  gap: 12px;
}

.lacks {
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
  .sheet {
    padding: 16px 14px;
  }

  .pair,
  .three {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
