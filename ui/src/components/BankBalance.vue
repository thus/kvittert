<script setup lang="ts">
import { computed } from 'vue'

import { idOf, numbered, type Account, type Books } from '../books'
import { formatAmount } from '../money'
import type { Reconciled } from '../reconcile'
import { formatDay, t } from '../text'

/** Whether an account is as the bank says, and if not, why. */
const { found } = defineProps<{ books: Books; account: Account; found: Reconciled }>()

const same = computed(() => found.bank === found.books)
/** What to add to the accounts to come to what the bank has. */
const parts = computed(() =>
  [
    { what: t.balance.open(found.open.count), sum: found.open.sum },
    { what: t.balance.skipped(found.skipped.count), sum: found.skipped.sum },
    { what: t.balance.later(found.later.count), sum: found.later.sum },
    { what: t.balance.ahead(found.ahead.count), sum: -found.ahead.sum },
  ].filter(({ sum }) => sum !== 0),
)
/** Those of many are not all shown. */
const SHOWN = 10
</script>

<template>
  <article>
    <div class="title">
      <h3>{{ numbered(account) }}</h3>
      <span class="tag" :class="same ? 'ok' : 'due'">{{
        same ? t.balance.same : t.balance.apart
      }}</span>
    </div>
    <table class="table small">
      <tbody>
        <tr>
          <th scope="row">{{ t.balance.books(formatDay(found.day)) }}</th>
          <td class="amount">{{ formatAmount(found.books) }}</td>
        </tr>
        <template v-if="!same">
          <tr v-for="{ what, sum } in parts" :key="what">
            <th scope="row">{{ what }}</th>
            <td class="amount">{{ formatAmount(sum) }}</td>
          </tr>
          <tr v-if="found.unseen.sum !== 0">
            <th scope="row">
              {{ t.balance.unseen }}
              <template v-for="(entry, at) in found.unseen.entries.slice(0, SHOWN)" :key="entry.id"
                >{{ at > 0 ? ', ' : ''
                }}<RouterLink :to="`/entries/${entry.id}`">{{
                  idOf(books, entry)
                }}</RouterLink></template
              ><template v-if="found.unseen.entries.length > SHOWN">
                {{ t.banking.more(found.unseen.entries.length - SHOWN) }}</template
              >
            </th>
            <td class="amount">{{ formatAmount(-found.unseen.sum) }}</td>
          </tr>
          <tr v-if="found.rest !== 0">
            <th scope="row">
              {{ t.balance.rest }}
              <span class="hint">{{ t.balance.restHint(formatDay(books.begins)) }}</span>
            </th>
            <td class="amount">{{ formatAmount(found.rest) }}</td>
          </tr>
        </template>
        <tr class="total">
          <th scope="row">{{ t.balance.bank(formatDay(found.day)) }}</th>
          <td class="amount">{{ formatAmount(found.bank) }}</td>
        </tr>
      </tbody>
    </table>
  </article>
</template>

<style scoped>
article {
  padding: 14px 20px 8px;
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--sheet);
}

.title {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px 10px;
  margin-bottom: 8px;
}

h3 {
  overflow-wrap: anywhere;
}

.tag.ok {
  color: var(--ok);
}

.hint {
  display: block;
}

.table :is(th, td) {
  padding-inline: 0;
}

.amount {
  padding-left: 16px;
  white-space: nowrap;
}

@media (max-width: 800px) {
  article {
    padding-inline: 14px;
  }
}
</style>
