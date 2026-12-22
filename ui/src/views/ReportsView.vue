<script setup lang="ts">
import { computed, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { api } from '../api'
import { idOf, loadBooks, usePath, yearName, type Entry } from '../books'
import AnnualAccounts from '../components/AnnualAccounts.vue'
import GeneralLedger from '../components/GeneralLedger.vue'
import JournalTable from '../components/JournalTable.vue'
import LoadFailed from '../components/LoadFailed.vue'
import YearField from '../components/YearField.vue'
import { followFocus } from '../focus'
import {
  activitiesOf,
  balanceOf,
  csv,
  download,
  hasBefore,
  isOver,
  ledgersOf,
  postingRows,
  resultOf,
  type Cell,
  type Report,
} from '../reports'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { loadOfYear, useYear } from '../useYear'

/** The accounts of a year, to read, print and take to a spreadsheet. */
const KINDS = ['accounts', 'ledger', 'journal'] as const
type Kind = (typeof KINDS)[number]
const organization = useOrganization()
const route = useRoute()
const router = useRouter()
const path = usePath()
const kind = computed<Kind>(() => KINDS.find((each) => each === route.query.kind) ?? 'accounts')
const { data: books, error: booksError, reload: reloadBooks } = loadBooks()
const year = useYear(books)
const {
  data: loaded,
  begun,
  error: loadError,
  reload,
} = loadOfYear(year, async (of) => {
  const [report, entries] = await Promise.all([
    api.get<Report>(`${path}/reports/${String(of)}`),
    api.get<Entry[]>(`${path}/entries?year=${String(of)}`),
  ])
  return { report, entries }
})
const failed = computed(() => booksError.value ?? loadError.value)
followFocus(() => books.value !== undefined && begun.value)
const title = computed(() =>
  books.value ? t.report.title(yearName(books.value, year.value)) : t.reports,
)
watchEffect(() => {
  // Which is also what a PDF is saved as.
  document.title = `${title.value} - ${organization?.name ?? t.app}`
})
const choose = (chosen: Kind) => {
  void router.replace({ query: { ...route.query, kind: chosen } })
}
const print = () => {
  window.print()
}

/** What is shown, as rows of a spreadsheet. */
function cells(): Cell[][] {
  const now = books.value
  if (!now || !loaded.value) return []
  const { report, entries } = loaded.value
  const { list, entry } = t
  if (kind.value === 'journal') {
    const head = [list.id, list.day, list.text, t.report.party, t.report.account, list.activity]
    return postingRows(now, entries, [...head, entry.debit, entry.credit])
  }
  if (kind.value === 'ledger') {
    const head = [t.setting.number, t.report.account, list.id, list.day, list.text, list.activity]
    return [
      [...head, entry.debit, entry.credit, t.report.balanceAfter],
      ...ledgersOf(now, report, entries).flatMap(({ of, opening, rows }): Cell[][] => [
        [String(of.number), of.name, '', report.from, t.report.opening, '', '', '', opening],
        ...rows.map(({ entry: each, activity, amount, balance }): Cell[] => [
          String(of.number),
          of.name,
          idOf(now, each),
          each.day,
          each.description,
          activity,
          amount > 0 ? amount : '',
          amount < 0 ? -amount : '',
          balance,
        ]),
      ]),
    ]
  }
  const result = resultOf(now, report)
  const { assets, debt, equity } = balanceOf(now, report)
  const texts = t.report
  const before = (last: Cell) => (hasBefore(now, report) ? [last] : [])
  return [
    [texts.result, '', yearName(now, year.value), ...before(yearName(now, year.value - 1))],
    ...(['income', 'expense'] as const).flatMap((of): Cell[][] => [
      ...result[of].rows.map(({ category, amount, before: last }): Cell[] => [
        String(category.number),
        category.name,
        amount,
        ...before(last),
      ]),
      [
        '',
        of === 'income' ? texts.sumIncome : texts.sumExpense,
        result[of].amount,
        ...before(result[of].before),
      ],
    ]),
    ['', texts.profit, result.amount, ...before(result.before)],
    [],
    [texts.balance, '', texts.start, isOver(now, report) ? texts.end : texts.now],
    ...[...assets.rows, ...debt.rows].map(({ account, opening, closing }): Cell[] => [
      String(account.number),
      account.name,
      opening,
      closing,
    ]),
    ['', texts.sumAssets, assets.opening, assets.closing],
    ['', texts.sumDebt, debt.opening, debt.closing],
    ['', texts.equity, equity.opening, equity.closing],
    [],
    [texts.activities, '', texts.income, texts.expense, list.result],
    ...activitiesOf(now, report).flatMap(({ name, rows, income, expenses }): Cell[][] => [
      ['', name || t.activity.without, income, expenses, income + expenses],
      ...rows.map(({ category, amount }): Cell[] => [
        String(category.number),
        category.name,
        ...(category.kind === 'income' ? [amount, ''] : ['', amount]),
        '',
      ]),
    ]),
  ]
}
function save() {
  if (!books.value) return
  const name = `${t.report[kind.value]} ${yearName(books.value, year.value)}`
  download(`${name.replace('/', '-')}.csv`, csv(cells()))
}
</script>

<template>
  <LoadFailed
    v-if="(!books || !begun) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload())"
  />
  <main v-else-if="books && begun" id="main" class="page medium stack" tabindex="-1">
    <div class="controls screen">
      <div class="tabs" role="group" :aria-label="t.report.kind">
        <button
          v-for="each in KINDS"
          :key="each"
          type="button"
          :aria-pressed="kind === each"
          @click="choose(each)"
        >
          {{ t.report[each] }}
        </button>
      </div>
      <YearField v-model="year" :books="books" />
      <div class="row out">
        <button type="button" class="btn" :disabled="!loaded" @click="save">
          {{ t.report.sheet }}
        </button>
        <button type="button" class="btn" :disabled="!loaded" @click="print">
          {{ t.report.print }}
        </button>
      </div>
    </div>
    <p v-if="failed" class="notice bad screen" role="alert">{{ errorText(failed) }}</p>
    <template v-if="loaded">
      <div>
        <p class="quiet">{{ organization?.name }}</p>
        <h1>{{ kind === 'accounts' ? title : `${t.report[kind]} ${yearName(books, year)}` }}</h1>
        <p class="quiet">
          {{ t.report.period(formatDay(loaded.report.from), formatDay(loaded.report.to)) }}
        </p>
        <p v-if="!isOver(books, loaded.report)" class="quiet">
          {{ t.report.soFar(formatDay(books.today)) }}
        </p>
      </div>
      <AnnualAccounts v-if="kind === 'accounts'" :books="books" :report="loaded.report" />
      <p v-else-if="loaded.entries.length === 0" class="empty">{{ t.report.empty }}</p>
      <GeneralLedger
        v-else-if="kind === 'ledger'"
        :books="books"
        :report="loaded.report"
        :entries="loaded.entries"
      />
      <JournalTable v-else :books="books" :entries="loaded.entries" />
    </template>
  </main>
</template>

<style scoped>
.controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px 24px;
}

.out {
  margin-left: auto;
}

@media (max-width: 640px) {
  .out {
    margin-left: 0;
  }
}
</style>
