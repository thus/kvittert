<script setup lang="ts">
import { computed, ref, shallowRef, useId, useTemplateRef, watchEffect } from 'vue'

import { api } from '../api'
import { idOf, loadBooks, moneyIn, nameIn, openDay, usePath, type Entry } from '../books'
import BankBalance from '../components/BankBalance.vue'
import BankFileDialog from '../components/BankFileDialog.vue'
import ConfirmAllDialog from '../components/ConfirmAllDialog.vue'
import LoadFailed from '../components/LoadFailed.vue'
import { followFocus } from '../focus'
import { suggest, type BankLine, type Suggestion } from '../matching'
import { formatAmount } from '../money'
import { latestBalance, reconcile, type Balance } from '../reconcile'
import { takeRecorded } from '../recorded'
import { useOrganization } from '../session'
import { errorText, formatDay, formatMoment, t } from '../text'
import { useAction, useLoad } from '../useLoad'

/** What the bank's files say has happened, and what records each of it. */
interface Bank {
  lines: BankLine[]
  imports: {
    id: string
    account: string
    file: string
    lines: number
    used: boolean
    importedBy: string
    importedAt: string
    balance: Balance | null
  }[]
}
const treasurer = useOrganization()?.treasurer === true
const path = usePath()
const id = useId()
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const {
  data: loaded,
  error: loadError,
  reload,
} = useLoad(
  () => null,
  async () => {
    const [bank, entries] = await Promise.all([
      api.get<Bank>(`${path}/bank`),
      api.get<Entry[]>(`${path}/entries`),
    ])
    return { ...bank, entries }
  },
)
const failed = computed(() => booksError.value ?? loadError.value)
followFocus(() => books.value !== undefined && loaded.value !== undefined)
watchEffect(() => {
  document.title = `${t.bank} - ${t.app}`
})

const accounts = computed(() =>
  (books.value ? moneyIn(books.value) : []).filter(({ closed }) => !closed),
)
/** Each account that the bank has told the balance of, and how it is with the accounts. */
const balances = computed(() => {
  const now = loaded.value
  return (books.value ? moneyIn(books.value) : []).flatMap((account) => {
    const balance = now && latestBalance(now.imports, account.id)
    return balance ? [{ account, found: reconcile(account, balance, now.lines, now.entries) }] : []
  })
})
const all = ref(false)
const isOpen = ({ entry, skipped }: BankLine) => !entry && !skipped
const open = computed(() => (loaded.value?.lines ?? []).filter(isOpen))
/** All of them are many after some years, of which the first are the latest. */
const MANY = 200
const limit = ref(MANY)
const ofChoice = computed(() => (all.value ? (loaded.value?.lines ?? []) : open.value))
const shown = computed(() => ofChoice.value.slice(0, limit.value))
const suggestions = computed(() =>
  books.value && loaded.value && treasurer
    ? suggest(books.value, loaded.value.lines, loaded.value.entries)
    : new Map<string, Suggestion>(),
)
function saying(found: Suggestion): string {
  const now = books.value
  if (!now) return ''
  if ('is' in found) return t.banking.is(idOf(now, found.is), found.is.description)
  if ('moves' in found) return t.banking.moves(found.moves.name)
  const parties = [...new Set(found.pays.map(({ party }) => party ?? ''))].filter(Boolean)
  return `${t.banking.pays(found.pays.map((each) => idOf(now, each)).join(', '))} (${parties.join(', ')})`
}
/** What is said once it is confirmed. */
function confirmed(found: Suggestion): string {
  const now = books.value
  if (!now) return ''
  if ('is' in found) return t.banking.linked(idOf(now, found.is))
  if ('moves' in found) return t.banking.moved
  return t.banking.paid(found.pays.map((each) => idOf(now, each)).join(', '))
}
/** What is said of each, with its suggestion. */
const describe = (lines: BankLine[]) =>
  lines.map((line) => {
    const found = suggestions.value.get(line.id)
    const day = recordedOn(line)
    const moved = found && !('is' in found) && day !== line.day
    const what = found ? saying(found) : ''
    return { line, found, what: moved ? `${what} ${t.closing.recordedOn(formatDay(day))}` : what }
  })
const rows = computed(() => describe(shown.value))
/** All that something is suggested for. */
const suggested = computed(() =>
  describe(open.value).flatMap(({ line, found, what }) => (found ? [{ line, found, what }] : [])),
)
/** Those looked over, before all are confirmed. */
const reviewed = shallowRef<typeof suggested.value>()

const { busy, error, run } = useAction()
const just = takeRecorded()
/** Begins with what one comes from recording. */
const told = ref<(() => string) | undefined>(
  just === undefined
    ? undefined
    : () => {
        const entry = loaded.value?.entries.find(({ id }) => id === just)
        return books.value && entry ? t.entry.saved(idOf(books.value, entry)) : ''
      },
)
const tabs = useTemplateRef<HTMLElement>('tabs')
const reloadAll = () => Promise.all([reloadBooks(), reload()])
/** Does `action`, and shows what came of it, also if it failed as someone else was before. */
async function change(action: () => Promise<unknown>, done?: () => string) {
  told.value = undefined
  const ok = await run(async () => {
    // Nothing else is done until one sees what came of it.
    await action().finally(reloadAll)
  })
  if (ok) told.value = done
  // The button that was pressed is gone with its line.
  if (document.activeElement === document.body) tabs.value?.focus()
}

/** What is recorded of each line, so that it is once however often one asks. */
const makes = new Map<string, string>()
const recordedOn = ({ day }: BankLine) => (books.value ? openDay(books.value, day) : day)
function record(line: BankLine, found: Suggestion): Promise<unknown> {
  if ('is' in found) {
    return api.put(`${path}/bank/${line.id}`, { entry: found.is.id, skipped: false })
  }
  const made = makes.get(line.id) ?? crypto.randomUUID()
  makes.set(line.id, made)
  if ('moves' in found) {
    const [from, to] =
      line.amount > 0 ? [found.moves.id, line.account] : [line.account, found.moves.id]
    const name = (id: string) => nameIn(books.value?.accounts ?? [], id)
    return api.post(`${path}/entries`, {
      id: made,
      kind: 'transfer',
      day: recordedOn(line),
      description: t.entry.transferText(name(from), name(to)),
      party: null,
      noReceipt: '',
      account: from,
      to,
      amount: Math.abs(line.amount),
      lines: [],
      receipts: [],
      corrects: null,
      bankLine: line.id,
      unlessThere: true,
    })
  }
  return api.post(`${path}/payments`, {
    id: made,
    day: recordedOn(line),
    account: line.account,
    outlays: found.pays.map((outlay) => outlay.id),
    bankLine: line.id,
  })
}
const confirm = (line: BankLine, found: Suggestion) =>
  change(
    () => record(line, found),
    () => confirmed(found),
  )
function review() {
  if (!busy.value) reviewed.value = suggested.value
}
/** One after the other. Those before one that fails are recorded, which is told. */
async function confirmAll(all: typeof suggested.value) {
  let done = 0
  await change(
    async () => {
      for (const { line, found } of all) {
        // What is moved is recorded once: the other account's transaction is then of that entry.
        const now = 'moves' in found ? suggestions.value.get(line.id) : undefined
        await record(line, now && 'is' in now ? now : found)
        done++
        if ('moves' in found) await reload()
      }
    },
    () => t.banking.allConfirmed(all.length),
  )
  if (done > 0 && done < all.length) told.value = () => t.banking.someConfirmed(done, all.length)
}
const set = (line: BankLine, skipped: boolean) =>
  change(() => api.put(`${path}/bank/${line.id}`, { entry: null, skipped }))
const undo = (file: Bank['imports'][number]) =>
  change(
    () => api.delete(`${path}/bank/imports/${file.id}`),
    () => t.banking.undone(file.file),
  )

const chooser = useTemplateRef<HTMLInputElement>('chooser')
const file = ref<File>()
/** Counts them, for each to have a dialog of its own: that of the last may still be closing. */
const choice = ref(0)
function choose() {
  file.value = chooser.value?.files?.[0]
  choice.value++
  // For the same one to be chosen again.
  if (chooser.value) chooser.value.value = ''
}
async function added(say: () => string) {
  all.value = false
  await reloadAll()
  told.value = say
}
</script>

<template>
  <LoadFailed v-if="(!books || !loaded) && failed" :error="failed" @retry="reloadAll" />
  <main v-else-if="books && loaded" id="main" class="page stack" tabindex="-1">
    <div class="head">
      <h1>{{ t.bank }}</h1>
      <template v-if="treasurer && accounts.length > 0">
        <input
          ref="chooser"
          type="file"
          accept=".csv,.txt,text/csv"
          class="sr-only"
          tabindex="-1"
          :aria-label="t.banking.upload"
          @change="choose"
        />
        <button type="button" class="btn primary" @click="chooser?.click()">
          {{ t.banking.upload }}
        </button>
      </template>
    </div>
    <p v-if="treasurer" class="hint">
      {{ accounts.length > 0 ? t.banking.howTo : t.banking.noAccounts }}
    </p>
    <p v-if="error || failed" class="notice bad" role="alert">{{ errorText(error ?? failed) }}</p>
    <p role="status" :class="{ notice: told?.() }">{{ told?.() }}</p>
    <p v-if="loaded.lines.length === 0" class="empty">{{ t.banking.nothing }}</p>
    <template v-else>
      <div class="row between">
        <div ref="tabs" class="tabs" role="group" :aria-label="t.bank" tabindex="-1">
          <button type="button" :aria-pressed="!all" @click="all = false">
            {{ t.banking.open }} ({{ open.length }})
          </button>
          <button type="button" :aria-pressed="all" @click="all = true">
            {{ t.banking.all }} ({{ loaded.lines.length }})
          </button>
        </div>
        <button
          v-if="!all && suggested.length > 1"
          type="button"
          class="btn"
          :aria-disabled="busy"
          @click="review"
        >
          {{ t.banking.confirmAll(suggested.length) }}
        </button>
      </div>
      <p v-if="shown.length === 0" class="empty">{{ t.banking.nothingOpen }}</p>
      <ul v-else class="list" :aria-label="t.bank">
        <li v-for="{ line, found, what } in rows" :key="line.id">
          <div class="what">
            <p class="text">{{ line.description }}</p>
            <p class="small quiet">
              {{ formatDay(line.day) }} · {{ nameIn(books.accounts, line.account) }}
            </p>
            <p v-if="found" class="small found">{{ what }}</p>
          </div>
          <span class="amount">{{ formatAmount(line.amount) }}</span>
          <div class="do">
            <template v-if="line.entry">
              <RouterLink :to="`/entries/${line.entry.id}`">{{
                idOf(books, line.entry)
              }}</RouterLink>
              <button
                v-if="treasurer"
                type="button"
                class="btn small"
                :aria-disabled="busy"
                :aria-label="t.banking.unlinkWho(line.description)"
                @click="set(line, false)"
              >
                {{ t.banking.unlink }}
              </button>
            </template>
            <template v-else-if="line.skipped">
              <span class="tag">{{ t.banking.skipped }}</span>
              <button
                v-if="treasurer"
                type="button"
                class="btn small"
                :aria-disabled="busy"
                :aria-label="t.banking.unskipWho(line.description)"
                @click="set(line, false)"
              >
                {{ t.banking.unskip }}
              </button>
            </template>
            <template v-else-if="treasurer">
              <button
                v-if="found"
                type="button"
                class="btn small primary"
                :aria-disabled="busy"
                :aria-label="t.banking.confirmWho(what)"
                @click="confirm(line, found)"
              >
                {{ t.banking.confirm }}
              </button>
              <RouterLink
                :to="`/entries/new?line=${line.id}`"
                class="btn small"
                :aria-label="t.banking.recordWho(line.description)"
                >{{ t.banking.record }}</RouterLink
              >
              <button
                type="button"
                class="btn small"
                :aria-disabled="busy"
                :aria-label="t.banking.skipWho(line.description)"
                @click="set(line, true)"
              >
                {{ t.banking.skip }}
              </button>
            </template>
            <span v-else class="tag">{{ t.banking.notRecorded }}</span>
          </div>
        </li>
      </ul>
      <button
        v-if="ofChoice.length > shown.length"
        type="button"
        class="btn more"
        @click="limit += MANY"
      >
        {{ t.banking.more(ofChoice.length - shown.length) }}
      </button>
    </template>
    <section v-if="balances.length > 0" class="stack tight" :aria-labelledby="`${id}-balances`">
      <h2 :id="`${id}-balances`">{{ t.balance.title }}</h2>
      <BankBalance
        v-for="{ account, found } in balances"
        :key="account.id"
        :books="books"
        :account="account"
        :found="found"
      />
    </section>
    <section v-if="loaded.imports.length > 0" class="stack tight" :aria-labelledby="`${id}-files`">
      <h2 :id="`${id}-files`">{{ t.banking.files }}</h2>
      <ul class="list">
        <li v-for="each in loaded.imports" :key="each.id">
          <div class="what">
            <p>{{ each.file }}</p>
            <p class="small quiet">
              {{ nameIn(books.accounts, each.account) }} · {{ t.banking.lines(each.lines) }} ·
              {{ t.banking.by(each.importedBy, formatMoment(each.importedAt)) }}
            </p>
          </div>
          <button
            v-if="treasurer && !each.used"
            type="button"
            class="btn small"
            :aria-disabled="busy"
            :aria-label="t.banking.undoWho(each.file)"
            @click="undo(each)"
          >
            {{ t.banking.undo }}
          </button>
        </li>
      </ul>
    </section>
    <ConfirmAllDialog
      v-if="reviewed"
      :books="books"
      :rows="reviewed"
      @confirm="confirmAll(reviewed)"
      @close="reviewed = undefined"
    />
    <BankFileDialog
      v-if="file"
      :key="choice"
      :books="books"
      :file="file"
      :accounts="accounts"
      @added="added"
      @close="file = undefined"
    />
  </main>
</template>

<style scoped>
.head {
  margin-bottom: 0;
}

.stack {
  gap: 20px;
}

.stack.tight {
  gap: 12px;
}

[role='status']:empty {
  display: none;
}

.between {
  justify-content: space-between;
}

li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 20px;
  padding: 12px 20px;
}

.what {
  flex: 1 1 14rem;
  min-width: 0;
  overflow-wrap: anywhere;
}

.text {
  font-weight: 600;
}

.found {
  margin-top: 4px;
  color: var(--ok);
}

.do {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  min-width: 290px;
}

.more {
  justify-self: center;
}

@media (max-width: 800px) {
  li {
    padding: 12px 14px;
  }

  .what {
    flex-basis: calc(100% - 130px);
  }

  .do {
    flex-basis: 100%;
    justify-content: flex-start;
    min-width: 0;
  }
}
</style>
