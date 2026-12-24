<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError, type MadeInvitation, type Roles } from '../api'
import { errorText, t } from '../text'
import { useDialog } from '../useDialog'
import { useAction } from '../useLoad'
import InvitationLink from './InvitationLink.vue'
import RoleFields from './RoleFields.vue'

/**
 * Makes an invitation, and then shows its link, which is told only once. With `first`, for whoever
 * is to be the first administrator of one that waits for them, in place of the one it was for.
 */
const { organization, first } = defineProps<{ organization: string; first: string | null }>()
const emit = defineEmits<{ close: []; made: [] }>()

const id = useId()
const field = useTemplateRef<HTMLInputElement>('field')
const name = ref(first ?? '')
const roles = ref<Roles>({ treasurer: false, administrator: false })
const made = ref<MadeInvitation>()
const { busy, error, run } = useAction()
const { hold, closed, close } = useDialog(busy, () => {
  emit('close')
})
const wrongName = computed(
  () => error.value instanceof ApiError && ['required', 'too_long'].includes(error.value.code),
)

async function make() {
  const [route, body] =
    first !== null
      ? ['first-invitation', { name: name.value }]
      : ['invitations', { name: name.value, ...roles.value }]
  const ok = await run(async () => {
    made.value = await api.post<MadeInvitation>(`/api/organizations/${organization}/${route}`, body)
  })
  await nextTick()
  if (ok) emit('made')
  else if (wrongName.value) field.value?.focus()
}
</script>

<template>
  <dialog ref="dialog" :aria-labelledby="`${id}-heading`" @cancel="hold" @close="closed">
    <form v-if="!made" class="stack" novalidate @submit.prevent="make">
      <h2 :id="`${id}-heading`">{{ first !== null ? t.organizations.newLink : t.inviteTitle }}</h2>
      <p v-if="error && !wrongName" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <div class="field">
        <label :for="`${id}-name`">{{ t.inviteWho }}</label>
        <p :id="`${id}-hint`" class="hint">{{ t.inviteWhoHint }}</p>
        <input
          :id="`${id}-name`"
          ref="field"
          v-model="name"
          type="text"
          autocomplete="off"
          maxlength="100"
          autofocus
          :aria-invalid="wrongName"
          :aria-describedby="wrongName ? `${id}-error ${id}-hint` : `${id}-hint`"
        />
        <p v-if="wrongName" :id="`${id}-error`" class="field-error small">{{ errorText(error) }}</p>
      </div>
      <RoleFields v-if="first === null" v-model="roles" />
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="close">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn primary" :aria-disabled="busy">{{ t.makeLink }}</button>
      </div>
    </form>
    <InvitationLink
      v-else
      :made="made"
      :name="name.trim()"
      :heading="`${id}-heading`"
      :once="first === null ? t.linkOnce : t.organizations.once"
      @close="close"
    />
  </dialog>
</template>

<style scoped>
dialog {
  width: min(520px, calc(100vw - 32px));
}

.stack {
  gap: 20px;
  padding: 24px;
  overflow: auto;
}
</style>
