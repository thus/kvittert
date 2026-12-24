<script setup lang="ts">
import { useId } from 'vue'

import { yearName, type Books } from '../books'
import { t } from '../text'

/** Which year a page is of. */
defineProps<{ books: Books; years: number[] }>()
const year = defineModel<number>({ required: true })
const id = useId()
</script>

<template>
  <div class="year">
    <label :for="id">{{ t.list.year }}</label>
    <select :id="id" v-model="year">
      <option v-for="each in years" :key="each" :value="each">
        {{ yearName(books, each) }}
      </option>
    </select>
  </div>
</template>

<style scoped>
.year {
  display: flex;
  align-items: center;
  gap: 8px;
}

label {
  font-weight: 600;
}

select {
  width: auto;
}
</style>
