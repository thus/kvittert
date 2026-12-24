<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef, watch, watchEffect } from 'vue'

import { api } from '../api'
import { writeBankNumber } from '../bankFile'
import {
  freeNumber,
  loadBooks,
  moneyIn,
  numbered,
  usePath,
  type Direction,
  type Item,
} from '../books'
import ItemDialog from '../components/ItemDialog.vue'
import LoadFailed from '../components/LoadFailed.vue'
import { followFocus } from '../focus'
import { formatAmount } from '../money'
import { useOrganization } from '../session'
import { errorText, formatDay, t } from '../text'
import { useAction } from '../useLoad'
import NotFoundView from './NotFoundView.vue'

/** What entries are recorded with, for the treasurer. */
const treasurer = useOrganization()?.treasurer === true
const path = usePath()
const id = useId()
const { data: books, error, reload } = loadBooks()
followFocus(() => books.value !== undefined || !treasurer)
const editing = ref<Item>()
const heading = useTemplateRef<HTMLElement>('heading')
const accountsHeading = useTemplateRef<HTMLElement>('accountsHeading')
watchEffect(() => {
  if (treasurer) document.title = `${t.settings} - ${t.app}`
})
const KINDS: readonly Direction[] = ['income', 'expense']

/** What was deleted last. */
type Kept = 'accounts' | 'categories'
const deleted = ref<{ of: Kept; name: string }>()
const { busy: adding, error: addError, run: runAdd } = useAction()
/** Names most have use for, to begin with, apart from those there are. */
const common = computed(() =>
  KINDS.flatMap((kind) =>
    t.setting.commonCategories[kind]
      .filter(
        ([, name]) =>
          !books.value?.categories.some(
            (each) => each.kind === kind && each.name.toLowerCase() === name.toLowerCase(),
          ),
      )
      .map(([number, name]) => ({ kind, number, name })),
  ),
)
/** Whether they are offered: to who has none, so that one that is deleted is not offered back. */
const offered = computed(
  () =>
    adding.value ||
    (books.value?.categories.length === 0 && !books.value.used) ||
    (addError.value !== undefined && common.value.length > 0),
)
async function addCommon() {
  deleted.value = undefined
  await runAdd(async () => {
    for (const category of common.value) {
      if (!books.value) return
      const number = freeNumber(books.value, category.number)
      await api.post(`${path}/categories`, { ...category, number })
      await reload()
    }
  })
  // Also as only some came.
  await reload()
  await nextTick()
  heading.value?.focus()
}
async function tellDeleted(of: Kept, name: string) {
  deleted.value = { of, name }
  await reload()
  // What opened the dialog is gone.
  const above = of === 'accounts' ? accountsHeading : heading
  above.value?.focus()
}
watch(editing, (now) => {
  if (now) deleted.value = undefined
})

const prefix = ref('')
const begins = ref('')
watch(
  books,
  (now, before) => {
    // Not over what is being written, as an account is added.
    if (!now || before) return
    prefix.value = now.prefix
    begins.value = now.begins
  },
  { immediate: true },
)
const { busy, error: setError, run } = useAction()
const saved = ref(false)
async function set() {
  saved.value = false
  const body = { prefix: prefix.value, begins: begins.value || '0001-01-01' }
  if (await run(() => api.put(`${path}/settings`, body))) {
    await reload()
    prefix.value = body.prefix.trim().toUpperCase()
    saved.value = true
  }
}
</script>

<template>
  <NotFoundView v-if="!treasurer" />
  <LoadFailed v-else-if="!books && error" :error="error" @retry="reload" />
  <main v-else-if="books" id="main" class="page narrow stack" tabindex="-1">
    <h1>{{ t.settings }}</h1>
    <section class="stack tight" :aria-labelledby="`${id}-accounts`">
      <div class="title">
        <h2 :id="`${id}-accounts`" ref="accountsHeading" tabindex="-1">{{ t.setting.accounts }}</h2>
        <button type="button" class="btn small" @click="editing = { of: 'accounts' }">
          {{ t.setting.newAccount }}
        </button>
      </div>
      <p class="hint">{{ t.setting.accountsHint }}</p>
      <p role="status" :class="deleted?.of === 'accounts' ? 'notice' : 'sr-only'">
        {{ deleted?.of === 'accounts' ? t.setting.deleted(deleted.name) : '' }}
      </p>
      <p v-if="moneyIn(books).length === 0" class="empty">{{ t.setting.noAccounts }}</p>
      <ul v-if="books.accounts.length > 0" class="list">
        <li v-for="account in books.accounts" :key="account.id">
          <div>
            <p class="name">
              {{ numbered(account) }}
              <span v-if="account.closed" class="tag">{{ t.setting.isClosed }}</span>
            </p>
            <p class="small quiet">
              {{ t.setting.kinds[account.kind]
              }}<template v-if="account.kind !== 'owed'">
                · {{ t.setting.openingShort(formatAmount(account.opening)) }}</template
              ><template v-if="account.bankNumber">
                · {{ writeBankNumber(account.bankNumber) }}</template
              >
            </p>
          </div>
          <button
            type="button"
            class="btn small"
            :aria-label="t.setting.change(account.name)"
            @click="editing = { of: 'accounts', item: account }"
          >
            {{ t.change }}
          </button>
        </li>
      </ul>
    </section>

    <section class="stack tight" :aria-labelledby="`${id}-categories`">
      <h2 :id="`${id}-categories`" ref="heading" tabindex="-1">{{ t.setting.categories }}</h2>
      <p role="status" :class="deleted?.of === 'categories' ? 'notice' : 'sr-only'">
        {{ deleted?.of === 'categories' ? t.setting.deleted(deleted.name) : '' }}
      </p>
      <p v-if="addError" class="notice bad" role="alert">{{ errorText(addError) }}</p>
      <div v-if="offered" class="empty row">
        {{ books.categories.length === 0 ? t.setting.noCategories : '' }}
        <button type="button" class="btn small" :aria-disabled="adding" @click="addCommon">
          {{ t.setting.common }}
        </button>
      </div>
      <div class="kinds">
        <section
          v-for="kind in KINDS"
          :key="kind"
          class="stack tight"
          :aria-labelledby="`${id}-${kind}`"
        >
          <div class="title">
            <h3 :id="`${id}-${kind}`">{{ t.setting[kind] }}</h3>
            <button type="button" class="btn small" @click="editing = { of: 'categories', kind }">
              {{ t.setting.newCategory[kind] }}
            </button>
          </div>
          <ul v-if="books.categories.some((each) => each.kind === kind)" class="list">
            <li v-for="each in books.categories.filter((one) => one.kind === kind)" :key="each.id">
              <p class="name">
                {{ numbered(each) }}
                <span v-if="each.closed" class="tag">{{ t.setting.isClosed }}</span>
              </p>
              <button
                type="button"
                class="btn small"
                :aria-label="t.setting.change(each.name)"
                @click="editing = { of: 'categories', kind, item: each }"
              >
                {{ t.change }}
              </button>
            </li>
          </ul>
        </section>
      </div>
    </section>

    <section class="stack tight" :aria-labelledby="`${id}-ids`">
      <h2 :id="`${id}-ids`">{{ t.setting.ids }}</h2>
      <p class="hint">{{ t.setting.idsHint }}</p>
      <dl v-if="books.settled" class="sheet fixed">
        <div>
          <dt class="quiet small">{{ t.setting.prefix }}</dt>
          <dd>{{ books.prefix }}</dd>
        </div>
        <div>
          <dt class="quiet small">{{ t.setting.begins }}</dt>
          <dd>{{ formatDay(books.begins) }}</dd>
        </div>
      </dl>
      <form v-else class="sheet stack" novalidate @submit.prevent="set">
        <p v-if="setError" class="notice bad" role="alert">{{ errorText(setError) }}</p>
        <div class="fixed">
          <div class="field">
            <label :for="`${id}-prefix`">{{ t.setting.prefix }}</label>
            <input
              :id="`${id}-prefix`"
              v-model="prefix"
              type="text"
              autocomplete="off"
              autocapitalize="characters"
              maxlength="8"
              :aria-describedby="`${id}-prefix-hint`"
            />
            <p :id="`${id}-prefix-hint`" class="hint">
              {{ t.setting.prefixExample(`${prefix.trim().toUpperCase()}-142`) }}
            </p>
          </div>
          <div class="field">
            <label :for="`${id}-begins`">{{ t.setting.begins }}</label>
            <input
              :id="`${id}-begins`"
              v-model="begins"
              type="date"
              :aria-describedby="`${id}-begins-hint`"
            />
            <p :id="`${id}-begins-hint`" class="hint">{{ t.setting.beginsHint }}</p>
          </div>
        </div>
        <div class="row">
          <button type="submit" class="btn" :aria-disabled="busy">{{ t.save }}</button>
          <span role="status">{{ saved ? t.setting.saved : '' }}</span>
        </div>
      </form>
    </section>
    <ItemDialog
      v-if="editing"
      :what="editing"
      @saved="reload"
      @deleted="(name) => tellDeleted(editing?.of === 'accounts' ? 'accounts' : 'categories', name)"
      @close="editing = undefined"
    />
  </main>
</template>

<style scoped>
.title,
li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

li {
  padding: 8px 14px;
}

li > :first-child {
  min-width: 0;
  overflow-wrap: anywhere;
}

.btn {
  flex: none;
}

.name {
  font-weight: 600;
}

.kinds,
.fixed {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 20px;
  align-items: start;
}

@media (max-width: 640px) {
  .kinds,
  .fixed {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
