<script setup lang="ts">
import { useId } from 'vue'

import type { Roles } from '../api'
import { t } from '../text'

/** What someone may do besides seeing everything. */
const roles = defineModel<Roles>({ required: true })
const id = useId()
const set = (role: keyof Roles, event: Event) => {
  roles.value = { ...roles.value, [role]: (event.target as HTMLInputElement).checked }
}
</script>

<template>
  <fieldset :aria-describedby="`${id}-hint`">
    <legend class="label">{{ t.rolesTitle }}</legend>
    <p :id="`${id}-hint`" class="hint">{{ t.rolesHint }}</p>
    <div class="choices">
      <label class="check">
        <input
          type="checkbox"
          :checked="roles.treasurer"
          :aria-describedby="`${id}-treasurer`"
          @change="set('treasurer', $event)"
        />
        {{ t.roles.treasurer }}
      </label>
      <p :id="`${id}-treasurer`" class="hint">{{ t.treasurerHint }}</p>
      <label class="check">
        <input
          type="checkbox"
          :checked="roles.administrator"
          :aria-describedby="`${id}-administrator`"
          @change="set('administrator', $event)"
        />
        {{ t.roles.administrator }}
      </label>
      <p :id="`${id}-administrator`" class="hint">{{ t.administratorHint }}</p>
    </div>
  </fieldset>
</template>

<style scoped>
.choices {
  display: grid;
  margin-top: 10px;
}

/* Below its name, past the box. */
.choices .hint {
  padding-left: 24px;
}

.choices .hint + .check {
  margin-top: 8px;
}

@media (max-width: 800px) {
  .choices .hint {
    margin-top: -8px;
  }
}
</style>
