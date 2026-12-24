<script setup lang="ts">
import { computed, onUnmounted, ref, watchEffect } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { api, signInAgain } from '../api'
import { loadBooks, usePath, yearName, yearOf, type Entry, years } from '../books'
import AnnualAccounts from '../components/AnnualAccounts.vue'
import CloseYearDialog from '../components/CloseYearDialog.vue'
import GeneralLedger from '../components/GeneralLedger.vue'
import JournalTable from '../components/JournalTable.vue'
import LoadFailed from '../components/LoadFailed.vue'
import OpenYearDialog from '../components/OpenYearDialog.vue'
import YearField from '../components/YearField.vue'
import { focusPage, followFocus } from '../focus'
import { download, isOver, type Report } from '../reports'
import { useOrganization } from '../session'
import { errorText, formatDay, formatMoment, t } from '../text'
import { useAction } from '../useLoad'
import { loadOfYear, useYear } from '../useYear'
import { gatherYear, KINDS, sheetOf, yearFileName, type Kind } from '../yearFile'
import { zip } from '../zip'

/** The accounts of a year, to read, print, take to a spreadsheet, and keep. */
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
/** The closing of the year, if it is closed. */
const closing = computed(() => books.value?.closings.find((each) => each.year === year.value))
/** Whether it is the next to be closed. */
const closable = computed(
  () =>
    organization?.treasurer === true &&
    books.value !== undefined &&
    loaded.value !== undefined &&
    isOver(books.value, loaded.value.report) &&
    yearOf(books.value, books.value.open) === year.value,
)
/** Whether it is the last that is closed, so that it can be opened. */
const openable = computed(
  () =>
    organization?.administrator === true &&
    closing.value !== undefined &&
    books.value?.closings[0] === closing.value,
)
/** With what is in the year by now, for one to see what one closes. */
function beginClosing() {
  changing.value = 'closing'
  void reload()
}
const changing = ref<'closing' | 'opening'>()
/** What was done with which year. */
const changed = ref<{ year: number; text: string }>()
async function reloadChanged() {
  const of = year.value
  const before = closing.value !== undefined
  // Others may have recorded in it until then.
  await Promise.all([reloadBooks(), reload()])
  // The button that was pressed is gone.
  void focusPage()
  if (!books.value || (closing.value !== undefined) === before) return
  const name = yearName(books.value, of)
  changed.value = { year: of, text: before ? t.closing.isOpen(name) : t.closing.isClosed(name) }
}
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

function save() {
  if (!books.value || !loaded.value) return
  const sheet = sheetOf(kind.value, { books: books.value, year: year.value, ...loaded.value })
  download(sheet.path, sheet.content)
}

const { busy: gathering, error: gatherError, run } = useAction()
/** Of which year all is being saved, or was last. */
const gathered = ref('')
/** How many of the receipts have come. */
const come = ref({ count: 0, all: 0 })
/** What is told of it, but not each receipt, which would be much to hear. */
const told = ref<() => string>()
const left = new AbortController()
onUnmounted(() => {
  left.abort()
})

/** Saves all reports and receipts of the year shown as one file: all of it, or nothing. */
async function saveAll() {
  const { value: now } = books
  if (!now || gathering.value) return
  const of = year.value
  const name = yearName(now, of)
  gathered.value = name
  come.value = { count: 0, all: 0 }
  told.value = () => t.report.gathering(name)
  const done = await run(async () => {
    const files = await gatherYear(path, of, left.signal, (count, all) => {
      come.value = { count, all }
    })
    const made = await zip(files, new Date())
    if (!left.signal.aborted) download(yearFileName(organization?.name ?? t.app, name, 'zip'), made)
  })
  if (left.signal.aborted) return
  told.value = done ? () => t.report.allSaved(name) : undefined
  signInAgain(gatherError.value)
}
</script>

<template>
  <LoadFailed
    v-if="(!books || !begun) && failed"
    :error="failed"
    @retry="(void reloadBooks(), void reload())"
  />
  <main v-else-if="books && begun" id="main" class="page stack" tabindex="-1">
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
      <YearField v-model="year" :books="books" :years="years(books)" />
      <div class="row out">
        <button type="button" class="btn" :disabled="!loaded" @click="save">
          {{ t.report.sheet }}
        </button>
        <button type="button" class="btn" :disabled="!loaded" @click="print">
          {{ t.report.print }}
        </button>
        <button
          type="button"
          class="btn"
          :disabled="!loaded && !gathering"
          :aria-disabled="gathering"
          @click="saveAll"
        >
          {{ t.report.all }}
        </button>
      </div>
    </div>
    <p v-if="failed" class="notice bad screen" role="alert">{{ errorText(failed) }}</p>
    <p v-if="gatherError" class="notice bad screen" role="alert">
      {{ t.report.allFailed(gathered) }} {{ errorText(gatherError) }}
    </p>
    <p :class="told ? 'quiet screen' : 'sr-only'">
      <span role="status">{{ told?.() }}</span>
      {{ gathering && come.all > 0 ? t.report.fetched(come.count, come.all) : '' }}
    </p>
    <p role="status" :class="changed?.year === year ? 'notice screen' : 'sr-only'">
      {{ changed?.year === year ? changed.text : '' }}
    </p>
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
        <p v-if="closing" class="quiet">
          {{ t.closing.closed(formatMoment(closing.at), closing.by) }}
        </p>
        <p
          v-if="kind === 'accounts' && (organization?.treasurer || books.budgets.length > 0)"
          class="screen"
        >
          <RouterLink :to="`/reports/budget?year=${year}`">{{
            t.budget.title(yearName(books, year))
          }}</RouterLink>
        </p>
      </div>
      <div v-if="closable" class="notice closing screen">
        <p>{{ t.closing.over }}</p>
        <button type="button" class="btn" @click="beginClosing">
          {{ t.closing.close }}
        </button>
      </div>
      <p v-if="openable" class="screen">
        <button type="button" class="btn" @click="changing = 'opening'">
          {{ t.closing.open }}
        </button>
      </p>
      <AnnualAccounts v-if="kind === 'accounts'" :books="books" :report="loaded.report" />
      <p v-else-if="loaded.entries.length === 0" class="empty">{{ t.report.empty }}</p>
      <GeneralLedger
        v-else-if="kind === 'ledger'"
        :books="books"
        :report="loaded.report"
        :entries="loaded.entries"
      />
      <JournalTable v-else :books="books" :entries="loaded.entries" />
      <CloseYearDialog
        v-if="changing === 'closing'"
        :books="books"
        :year="year"
        :last-day="loaded.report.to"
        @changed="reloadChanged"
        @close="changing = undefined"
      />
      <OpenYearDialog
        v-if="changing === 'opening'"
        :books="books"
        :year="year"
        @changed="reloadChanged"
        @close="changing = undefined"
      />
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

.closing {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px 24px;
}

@media (max-width: 640px) {
  .out {
    margin-left: 0;
  }
}
</style>
