<script setup lang="ts">
import { computed, ref, useId, useTemplateRef, watchEffect } from 'vue'

import { api } from '../api'
import {
  idOf,
  loadBooks,
  nameIn,
  stateOf,
  usePath,
  type Entry,
  type Receipt,
  type Reference,
} from '../books'
import LoadFailed from '../components/LoadFailed.vue'
import ReceiptField from '../components/ReceiptField.vue'
import ReceiptList from '../components/ReceiptList.vue'
import ReverseDialog from '../components/ReverseDialog.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import { wasRecorded } from '../recorded'
import { useOrganization } from '../session'
import { errorText, formatDay, formatMoment, t } from '../text'
import { answered, useUnsaved } from '../unsaved'
import { useAction, useLoad } from '../useLoad'

/** An entry, which can be corrected or reversed, but not changed. */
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
const recorded = wasRecorded(entryId)
const told = ref<() => string>()
const reversing = ref(false)
const main = useTemplateRef<HTMLElement>('main')

const name = computed(() => (books.value && entry.value ? idOf(books.value, entry.value) : ''))
watchEffect(() => {
  document.title = `${name.value || t.entries} - ${t.app}`
})
/** Whether it still stands, so that it can be corrected. */
const stands = computed(() => entry.value?.kind !== 'reversal' && !entry.value?.reversedBy)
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
  ]
  return all.flatMap(([label, to]) => (to ? [{ label, to }] : []))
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
        {{ name }}
        <span v-if="stateOf(entry)" class="tag">{{ stateOf(entry) }}</span>
      </p>
      <h1>{{ entry.description }}</h1>
    </div>
    <p v-if="recorded" class="notice">
      {{ t.entry.saved(name) }}
      <RouterLink to="/entries/new">{{ t.entry.another }}</RouterLink>
    </p>
    <div class="row">
      <button type="button" class="btn" @click="copy">{{ t.entry.copyId }}</button>
      <template v-if="treasurer && stands">
        <RouterLink :to="`/entries/${entry.id}/correct`" class="btn">{{
          t.entry.correct
        }}</RouterLink>
        <button type="button" class="btn" @click="reversing = true">{{ t.entry.reverse }}</button>
      </template>
      <span role="status">{{ told?.() }}</span>
    </div>

    <section class="sheet stack" :aria-label="name">
      <dl>
        <div>
          <dt>{{ t.entry.amount }}</dt>
          <dd class="total">{{ formatAmount(entry.total) }} {{ t.kr }}</dd>
        </div>
        <div>
          <dt>{{ t.entry.day }}</dt>
          <dd>{{ formatDay(entry.day) }}</dd>
        </div>
        <div>
          <dt>{{ t.entry.account }}</dt>
          <dd>{{ nameIn(books.accounts, entry.account) }}</dd>
        </div>
        <div v-if="entry.party">
          <dt>{{ incoming ? t.entry.paidBy : t.entry.paidTo }}</dt>
          <dd>{{ entry.party }}</dd>
        </div>
        <div v-if="entry.reason">
          <dt>{{ t.entry.reason }}</dt>
          <dd>{{ entry.reason }}</dd>
        </div>
        <div v-for="{ label, to } in links" :key="label">
          <dt>{{ label }}</dt>
          <dd>
            <RouterLink :to="`/entries/${to.id}`">{{ idOf(books, to) }}</RouterLink>
          </dd>
        </div>
      </dl>
      <ul class="list ruled" :aria-label="t.entry.lines">
        <li v-for="(line, index) in entry.lines" :key="index">
          <span class="of">
            {{ nameIn(books.categories, line.category) }}
            <span v-if="line.event" class="quiet">· {{ nameIn(books.events, line.event) }}</span>
          </span>
          <span class="amount">{{ formatAmount(line.amount) }}</span>
        </li>
      </ul>
      <p class="small quiet">
        {{ t.entry.recorded(entry.recordedBy, formatMoment(entry.recordedAt)) }}
      </p>
    </section>

    <section
      v-if="entry.kind !== 'reversal'"
      class="stack tight"
      :aria-labelledby="`${id}-receipts`"
    >
      <h2 :id="`${id}-receipts`">{{ t.entry.receipts }}</h2>
      <ReceiptList v-if="entry.receipts.length > 0" :receipts="entry.receipts" />
      <p v-else class="quiet">{{ entry.noReceipt ?? t.entry.noReceipts }}</p>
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

dd {
  overflow-wrap: anywhere;
}

.total {
  font-size: 20px;
  font-weight: 650;
  line-height: 1.3;
}

.list li {
  display: flex;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 0;
}

.of {
  min-width: 0;
  overflow-wrap: anywhere;
}
</style>
