<script setup lang="ts">
import { formatAmount } from '../money'
import { t } from '../text'

/** What was planned, and how much better or worse it went. Without a plan there is neither. */
defineProps<{ amount: number; budget: number | null }>()
</script>

<template>
  <template v-if="budget !== null">
    <td class="amount">{{ formatAmount(budget) }}</td>
    <td class="amount">{{ formatAmount(amount - budget) }}</td>
  </template>
  <td v-else colspan="2" class="none quiet small">{{ t.budget.unplanned }}</td>
</template>

<style scoped>
.none {
  text-align: right;
}
</style>
