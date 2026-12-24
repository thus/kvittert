<script setup lang="ts">
import { nextTick, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError, type MadeInvitation, type MadeOrganization } from '../api'
import { errorText, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'
import InvitationLink from './InvitationLink.vue'

/** Makes an organization, of one's own or for someone else, who then gets a link. */
const emit = defineEmits<{ close: []; made: [] }>()

const id = useId()
const nameField = useTemplateRef<HTMLInputElement>('nameField')
const administratorField = useTemplateRef<HTMLInputElement>('administratorField')
const name = ref('')
const own = ref(false)
const administrator = ref('')
const made = ref<MadeInvitation>()
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  emit('close')
})
/** Which field the server refused. */
const wrong = ref<'name' | 'administrator'>()

async function make() {
  wrong.value = undefined
  const blank = name.value.trim() === ''
  const ok = await run(async () => {
    const { id, invitation } = await api.post<MadeOrganization>('/api/organizations', {
      name: name.value,
      administrator: own.value ? null : administrator.value,
    })
    if (invitation) {
      made.value = invitation
      return
    }
    // Busy until its own page has come.
    window.location.assign(`/${id}/people`)
    await new Promise(() => undefined)
  })
  if (ok) {
    emit('made')
    return
  }
  const { code } = error.value instanceof ApiError ? error.value : { code: '' }
  // The name first, as the server reads it first.
  if (['required', 'too_long'].includes(code)) {
    wrong.value = own.value || blank ? 'name' : 'administrator'
  }
  await nextTick()
  if (wrong.value === 'name') nameField.value?.focus()
  if (wrong.value === 'administrator') administratorField.value?.focus()
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form v-if="!made" class="stack" novalidate @submit.prevent="make">
      <h2 :id="`${id}-heading`">{{ t.organizations.make }}</h2>
      <p v-if="error && !wrong" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <div class="field">
        <label :for="`${id}-name`">{{ t.setUp.name }}</label>
        <p :id="`${id}-name-hint`" class="hint">{{ t.setUp.example }}</p>
        <input
          :id="`${id}-name`"
          ref="nameField"
          v-model="name"
          type="text"
          autocomplete="off"
          maxlength="100"
          autofocus
          :aria-invalid="wrong === 'name'"
          :aria-describedby="
            wrong === 'name' ? `${id}-name-error ${id}-name-hint` : `${id}-name-hint`
          "
        />
        <p v-if="wrong === 'name'" :id="`${id}-name-error`" class="field-error small">
          {{ errorText(error) }}
        </p>
      </div>
      <fieldset>
        <legend class="label">{{ t.organizations.who }}</legend>
        <div class="choices">
          <label class="check">
            <input v-model="own" type="radio" :name="`${id}-who`" :value="false" />
            {{ t.organizations.someoneElse }}
          </label>
          <label class="check">
            <input v-model="own" type="radio" :name="`${id}-who`" :value="true" />
            {{ t.organizations.myself }}
          </label>
        </div>
      </fieldset>
      <div v-if="!own" class="field">
        <label :for="`${id}-administrator`">{{ t.inviteWho }}</label>
        <p :id="`${id}-administrator-hint`" class="hint">{{ t.organizations.whoHint }}</p>
        <input
          :id="`${id}-administrator`"
          ref="administratorField"
          v-model="administrator"
          type="text"
          autocomplete="off"
          maxlength="100"
          :aria-invalid="wrong === 'administrator'"
          :aria-describedby="
            wrong === 'administrator'
              ? `${id}-administrator-error ${id}-administrator-hint`
              : `${id}-administrator-hint`
          "
        />
        <p
          v-if="wrong === 'administrator'"
          :id="`${id}-administrator-error`"
          class="field-error small"
        >
          {{ errorText(error) }}
        </p>
      </div>
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="close">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn primary" :aria-disabled="busy">{{ t.setUp.make }}</button>
      </div>
    </form>
    <InvitationLink
      v-else
      :made="made"
      :heading="`${id}-heading`"
      :name="administrator.trim()"
      :once="t.organizations.once"
      @close="close"
    />
  </dialog>
</template>

<style scoped>
dialog {
  width: min(520px, calc(100vw - 32px));
}

form {
  padding: 24px;
  overflow: auto;
}

.stack {
  gap: 20px;
}

.choices {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 24px;
  margin-top: 8px;
}
</style>
