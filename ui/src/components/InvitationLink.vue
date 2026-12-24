<script setup lang="ts">
import { onMounted, ref, useId, useTemplateRef } from 'vue'

import type { MadeInvitation } from '../api'
import { formatMoment, t } from '../text'

/** The link of an invitation that is just made, to copy. It takes the place of a dialog's form. */
const { made, name, heading, once } = defineProps<{
  made: MadeInvitation
  /** Who it is for. */
  name: string
  /** The ID of its heading, which names the dialog. */
  heading: string
  /** What to do if it is lost. */
  once: string
}>()
const emit = defineEmits<{ close: [] }>()

const id = useId()
const address = useTemplateRef<HTMLInputElement>('address')
const copied = ref<'yes' | 'no'>()
onMounted(() => {
  address.value?.focus()
  address.value?.select()
})

async function copy() {
  copied.value = undefined
  try {
    await navigator.clipboard.writeText(made.url)
    copied.value = 'yes'
  } catch {
    copied.value = 'no'
    address.value?.select()
  }
}
</script>

<template>
  <div class="stack">
    <h2 :id="heading">{{ t.linkMade(name) }}</h2>
    <p>{{ t.linkText(formatMoment(made.expiresAt)) }}</p>
    <div class="field">
      <label :for="`${id}-address`">{{ t.link }}</label>
      <div class="address">
        <input :id="`${id}-address`" ref="address" type="text" readonly :value="made.url" />
        <button type="button" class="btn" @click="copy">{{ t.copy }}</button>
      </div>
      <p class="small" role="status">
        <span v-if="copied" :class="{ 'field-error': copied === 'no' }">{{
          copied === 'yes' ? t.copied : t.copyFailed
        }}</span>
      </p>
    </div>
    <p class="notice">{{ once }}</p>
    <div class="actions">
      <button type="button" class="btn primary" @click="emit('close')">{{ t.close }}</button>
    </div>
  </div>
</template>

<style scoped>
.stack {
  gap: 20px;
  padding: 24px;
  overflow: auto;
}

h2 {
  overflow-wrap: anywhere;
}

.address {
  display: flex;
  gap: 8px;
}

.address .btn {
  flex: none;
}

/* As high empty as with what it tells, so that nothing below it moves. */
[role='status'] {
  min-height: 1.55em;
}
</style>
