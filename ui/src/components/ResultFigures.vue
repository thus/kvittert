<script setup lang="ts">
import { formatAmount } from '../money'
import { t } from '../text'

/** What came in and went out, and what is left of it. */
defineProps<{ income: number; expenses: number }>()
</script>

<template>
  <dl>
    <div>
      <dt>{{ t.list.income }}</dt>
      <dd class="amount">{{ formatAmount(income) }}</dd>
    </div>
    <div>
      <dt>{{ t.list.expenses }}</dt>
      <dd class="amount">{{ formatAmount(expenses) }}</dd>
    </div>
    <div class="result">
      <dt>{{ t.list.result }}</dt>
      <dd class="amount">{{ formatAmount(income + expenses) }}</dd>
    </div>
  </dl>
</template>

<style scoped>
dl {
  display: grid;
  grid-template-columns: repeat(3, minmax(90px, 1fr));
  gap: 12px;
}

dt {
  color: var(--ink-2);
  font-size: 13px;
  text-align: right;
}

.result dd {
  font-weight: 650;
}

@media (max-width: 640px) {
  dt,
  dd {
    text-align: left;
  }
}
</style>
