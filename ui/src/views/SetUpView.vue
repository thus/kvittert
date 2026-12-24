<script setup lang="ts">
import { computed, ref, useId, useTemplateRef, watchEffect } from 'vue'

import { api, ApiError, type MadeOrganization } from '../api'
import { followFocus } from '../focus'
import { ALL } from '../session'
import { errorText, t } from '../text'
import { useAction } from '../useLoad'

/** Where one makes an organization of one's own, who may and has none. */
const id = useId()
const field = useTemplateRef<HTMLInputElement>('field')
const name = ref('')
const { busy, error, run } = useAction()
const wrongName = computed(
  () => error.value instanceof ApiError && ['required', 'too_long'].includes(error.value.code),
)
followFocus(() => true)
watchEffect(() => {
  document.title = `${t.setUp.title} - ${t.app}`
})

async function make() {
  await run(async () => {
    const { id } = await api.post<MadeOrganization>('/api/organizations', { name: name.value })
    // With who is signed in asked for anew, as a member of it. Busy until then.
    window.location.replace(`/${id}/people`)
    await new Promise(() => undefined)
  })
  if (wrongName.value) field.value?.focus()
}
</script>

<template>
  <main id="main" class="page narrow stack" tabindex="-1">
    <h1>{{ t.setUp.title }}</h1>
    <form class="sheet stack" novalidate @submit.prevent="make">
      <p>{{ t.setUp.text }}</p>
      <p v-if="error && !wrongName" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <div class="field">
        <label :for="`${id}-name`">{{ t.setUp.name }}</label>
        <p :id="`${id}-hint`" class="hint">{{ t.setUp.example }}</p>
        <input
          :id="`${id}-name`"
          ref="field"
          v-model="name"
          type="text"
          autocomplete="organization"
          maxlength="100"
          :aria-invalid="wrongName"
          :aria-describedby="wrongName ? `${id}-error ${id}-hint` : `${id}-hint`"
        />
        <p v-if="wrongName" :id="`${id}-error`" class="field-error small">{{ errorText(error) }}</p>
      </div>
      <div>
        <button type="submit" class="btn primary" :aria-disabled="busy">{{ t.setUp.make }}</button>
      </div>
    </form>
    <p>
      {{ t.setUp.forOthers }} <RouterLink :to="ALL">{{ t.organizations.all }}</RouterLink>
    </p>
  </main>
</template>
