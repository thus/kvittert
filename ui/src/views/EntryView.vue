<script setup lang="ts">
import { computed, ref, useId, useTemplateRef, watchEffect } from 'vue'

import { api } from '../api'
import {
  accountsOf,
  idOf,
  isUnpaid,
  loadBooks,
  nameIn,
  stateOf,
  usePath,
  yearName,
  yearOf,
  type Entry,
  type Receipt,
  type Reference,
} from '../books'
import LoadFailed from '../components/LoadFailed.vue'
import PayDialog from '../components/PayDialog.vue'
import ReceiptField from '../components/ReceiptField.vue'
import ReceiptList from '../components/ReceiptList.vue'
import ReverseDialog from '../components/ReverseDialog.vue'
import WordingDialog from '../components/WordingDialog.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import { takeRecorded } from '../recorded'
import { postedTo } from '../reports'
import { useOrganization } from '../session'
import { errorText, formatDay, formatMoment, t } from '../text'
import { answered, useUnsaved } from '../unsaved'
import { useAction, useLoad } from '../useLoad'

/** An entry, which can be corrected or reversed. Only its wording is changed. */
const { id: entryId } = defineProps<{ id: string }>()
const treasurer = useOrganization()?.treasurer === true
const path = `${usePath()}/entries/${encodeURIComponent(entryId)}`
const id = useId()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const {
  data: entry,
  error: entryError,
  reload,
} = useLoad(
  () => null,
  () => api.get<Entry>(path),
)
const failed = computed(() => entryError.value ?? booksError.value)
followFocus(() => books.value !== undefined && entry.value !== undefined)
const recorded = takeRecorded() === entryId
const told = ref<() => string>()
const reversing = ref(false)
const paying = ref(false)
const rewording = ref(false)
const main = useTemplateRef<HTMLElement>('main')

const name = computed(() => (books.value && entry.value ? idOf(books.value, entry.value) : ''))
watchEffect(() => {
  document.title = `${name.value || t.entries} - ${t.app}`
})
/** Whether it still stands, so that it can be corrected. */
const stands = computed(() => entry.value?.kind !== 'reversal' && !entry.value?.reversedBy)
/** One that is paid is not reversed before its payment is. */
const reversible = computed(() => stands.value && !entry.value?.paidBy)
/** Whether it is of a year that is closed, in which nothing changes. */
const closed = computed(
  () =>
    books.value !== undefined && entry.value !== undefined && entry.value.day < books.value.open,
)
const partyLabel = computed(() => {
  // Of money that moved nowhere, or what undid that.
  if (!entry.value?.account) return t.entry.outlayOf
  return incoming.value ? t.entry.paidBy : t.entry.paidTo
})
/** Whether money came in, or would have if it was not reversed. */
const incoming = computed(
  () =>
    books.value?.categories.find(({ id }) => id === entry.value?.lines[0]?.category)?.kind ===
    'income',
)
const links = computed(() => {
  const about = entry.value
  if (!about) return []
  const all: [string, Reference | null][] = [
    [t.entry.reverses, about.reverses],
    [t.entry.corrects, about.corrects],
    [t.entry.reversedBy, about.reversedBy],
    [t.entry.correctedBy, about.correctedBy],
    ...about.settles.map((outlay): [string, Reference] => [t.entry.paysFor, outlay]),
  ]
  return all.flatMap(([label, to]) => (to ? [{ label, to }] : []))
})

/** What it said each time before that was changed, of what was. */
const rewordings = computed(() => {
  const about = entry.value
  if (!about) return []
  const { said, notSaid, lacked } = t.entry
  const quoted = (text: string | null) => (text === null ? notSaid : said(text))
  return about.rewordings.map(({ by, at, was }, index) => {
    const then = about.rewordings[index - 1]?.was ?? about
    const all = [
      was.description !== then.description && said(was.description),
      was.party !== then.party && `${partyLabel.value}: ${quoted(was.party)}`,
      was.noReceipt !== then.noReceipt && `${lacked}: ${quoted(was.noReceipt)}`,
    ].filter(Boolean)
    return t.entry.reworded(by, formatMoment(at), all.join(', '))
  })
})

async function copy() {
  told.value = undefined
  try {
    await navigator.clipboard.writeText(name.value)
    told.value = () => t.entry.copied
  } catch {
    told.value = () => t.entry.notCopied
  }
}

const { busy: adding, error: addError, run } = useAction()
const field = useTemplateRef<InstanceType<typeof ReceiptField>>('field')
/** Those chosen, which are added only as one says so: they stay for good. */
const chosen = ref<Receipt[]>([])
/** While they are sent, rather than while they are uploaded. */
const sending = ref(false)
/** Whether one chose to lose them, and with them what is being uploaded. */
let discarded = false
async function add() {
  if (adding.value) return
  discarded = false
  told.value = undefined
  const ok = await run(async () => {
    if (!(await field.value?.settled())) return
    await answered()
    if (discarded) return
    const receipts = chosen.value.map((receipt) => receipt.id)
    if (receipts.length === 0) return
    sending.value = true
    try {
      await api.post(`${path}/receipts`, { receipts })
    } finally {
      sending.value = false
    }
    // More may have come meanwhile.
    chosen.value = chosen.value.filter((receipt) => !receipts.includes(receipt.id))
    told.value = () => t.entry.receiptsAdded
  })
  if (ok) await reload()
}
useUnsaved({
  changed: () => chosen.value.length > 0 || (!discarded && field.value?.uploading() === true),
  discard: () => {
    chosen.value = []
    discarded = true
  },
  saving: sending,
})

async function paid() {
  await reload()
  if (entry.value && !isUnpaid(entry.value)) main.value?.focus()
}
async function reversed() {
  await reload()
  // Else the focus is back at the button, which is still there.
  if (!stands.value) main.value?.focus()
}
</script>

<template>
  <LoadFailed
    v-if="(!books || !entry) && failed"
    :error="failed"
    @retry="(void reload(), void reloadBooks())"
  />
  <main v-else-if="books && entry" id="main" ref="main" class="page narrow stack" tabindex="-1">
    <div>
      <p class="quiet">
        <RouterLink to="/entries">{{ t.entries }}</RouterLink> · {{ name }} ·
        {{ t.entry.kinds[entry.kind] }}
        <span
          v-if="stateOf(entry) && stateOf(entry) !== t.entry.kinds[entry.kind]"
          class="tag"
          :class="{ due: isUnpaid(entry) }"
          >{{ stateOf(entry) }}</span
        >
      </p>
      <h1>{{ entry.description }}</h1>
    </div>
    <p v-if="recorded" class="notice">
      {{ t.entry.saved(name) }}
      <RouterLink to="/entries/new">{{ t.entry.another }}</RouterLink>
    </p>
    <div v-if="isUnpaid(entry)" class="notice due">
      <p>
        {{
          t.entry.toPay(
            entry.party ?? '',
            formatAmount(Math.abs(entry.total)),
            nameIn(books.accounts, entry.payFrom),
          )
        }}
        {{ t.entry.writeId(name) }}
      </p>
    </div>
    <div class="row">
      <button
        v-if="treasurer && isUnpaid(entry)"
        type="button"
        class="btn primary"
        @click="paying = true"
      >
        {{ t.pay.register }}
      </button>
      <button type="button" class="btn" @click="copy">{{ t.entry.copyId }}</button>
      <template v-if="treasurer && stands && !closed">
        <RouterLink
          v-if="entry.kind !== 'payment'"
          :to="`/entries/${entry.id}/correct`"
          class="btn"
          >{{ t.entry.correct }}</RouterLink
        >
        <button type="button" class="btn" @click="rewording = true">{{ t.entry.reword }}</button>
        <button v-if="reversible" type="button" class="btn" @click="reversing = true">
          {{ t.entry.reverse }}
        </button>
      </template>
      <span role="status">{{ told?.() }}</span>
    </div>
    <p v-if="treasurer && stands && closed" class="hint">
      {{ t.closing.entryStays(yearName(books, yearOf(books, entry.day))) }}
    </p>
    <p v-else-if="treasurer && stands && !reversible" class="hint">{{ t.entry.paidStays }}</p>

    <section class="sheet stack" :aria-label="name">
      <dl>
        <div>
          <dt>{{ t.entry.amount }}</dt>
          <dd class="total">
            {{ formatAmount(entry.kind === 'outlay' ? -entry.total : entry.total) }} {{ t.kr }}
          </dd>
        </div>
        <div>
          <dt>{{ t.entry.day }}</dt>
          <dd>{{ formatDay(entry.day) }}</dd>
        </div>
        <div v-if="entry.account">
          <dt>{{ t.entry.account }}</dt>
          <dd>{{ accountsOf(books, entry) }}</dd>
        </div>
        <div v-if="entry.payFrom">
          <dt>{{ t.entry.payFrom }}</dt>
          <dd>{{ nameIn(books.accounts, entry.payFrom) }}</dd>
        </div>
        <div v-if="entry.party">
          <dt>{{ partyLabel }}</dt>
          <dd>{{ entry.party }}</dd>
        </div>
        <div v-if="entry.reason">
          <dt>{{ t.entry.reason }}</dt>
          <dd>{{ entry.reason }}</dd>
        </div>
        <div v-if="entry.paidBy">
          <dt>{{ t.entry.isPaid }}</dt>
          <dd>
            {{ formatDay(entry.paidBy.day) }}, {{ nameIn(books.accounts, entry.paidBy.account) }},
            <RouterLink :to="`/entries/${entry.paidBy.id}`">{{
              idOf(books, entry.paidBy)
            }}</RouterLink>
          </dd>
        </div>
        <div v-for="{ label, to } in links" :key="`${label} ${to.id}`">
          <dt>{{ label }}</dt>
          <dd>
            <RouterLink :to="`/entries/${to.id}`">{{ idOf(books, to) }}</RouterLink>
          </dd>
        </div>
      </dl>
      <table class="table">
        <caption class="sr-only">
          {{
            t.entry.postings
          }}
        </caption>
        <thead>
          <tr>
            <th scope="col">{{ t.entry.postings }}</th>
            <th scope="col" class="amount">{{ t.entry.debit }}</th>
            <th scope="col" class="amount">{{ t.entry.credit }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(posting, index) in entry.postings" :key="index">
            <th scope="row">
              {{ postedTo(books, posting) }}
              <span v-if="posting.activity" class="quiet activity">{{
                nameIn(books.activities, posting.activity)
              }}</span>
            </th>
            <td class="amount">{{ posting.amount > 0 ? formatAmount(posting.amount) : '' }}</td>
            <td class="amount">{{ posting.amount < 0 ? formatAmount(-posting.amount) : '' }}</td>
          </tr>
        </tbody>
      </table>
      <p class="small quiet">
        {{ t.entry.recorded(entry.recordedBy, formatMoment(entry.recordedAt)) }}
      </p>
      <p v-for="(text, index) in rewordings" :key="index" class="small quiet reworded">
        {{ text }}
      </p>
    </section>

    <section
      v-if="entry.kind !== 'reversal' && entry.kind !== 'payment'"
      class="stack tight"
      :aria-labelledby="`${id}-receipts`"
    >
      <h2 :id="`${id}-receipts`">{{ t.entry.receipts }}</h2>
      <ReceiptList v-if="entry.receipts.length > 0" :receipts="entry.receipts" />
      <p v-else class="quiet">
        {{ entry.noReceipt ? t.entry.withoutReceipt(entry.noReceipt) : t.entry.noReceipts }}
      </p>
      <template v-if="treasurer && stands">
        <p v-if="addError" class="notice bad" role="alert">{{ errorText(addError) }}</p>
        <ReceiptField ref="field" v-model="chosen" :label="t.entry.moreReceipts" />
        <div v-if="chosen.length > 0" class="row">
          <button type="button" class="btn primary" :aria-disabled="adding" @click="add">
            {{ t.entry.addToEntry(name) }}
          </button>
          <span class="hint">{{ t.entry.addForGood }}</span>
        </div>
      </template>
    </section>
    <PayDialog
      v-if="paying"
      :books="books"
      :outlays="[entry]"
      @paid="paid"
      @close="paying = false"
    />
    <WordingDialog
      v-if="rewording"
      :books="books"
      :entry="entry"
      :party-label="partyLabel"
      @reworded="reload"
      @close="rewording = false"
    />
    <ReverseDialog
      v-if="reversing"
      :books="books"
      :entry="entry"
      @reversed="reversed"
      @close="reversing = false"
    />
  </main>
</template>

<style scoped>
dl {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
  gap: 16px;
}

dt {
  color: var(--ink-2);
  font-size: 13px;
}

dd,
.reworded {
  overflow-wrap: anywhere;
}

.total {
  font-size: 20px;
  font-weight: 650;
  line-height: 1.3;
}

.table :is(th, td):first-child {
  padding-left: 0;
}

.table :is(th, td):last-child {
  padding-right: 0;
}

.activity {
  display: block;
  font-size: 13px;
}

.notice.due {
  border-color: var(--warn);
  background: var(--warn-weak);
}
</style>
