<script setup lang="ts">
import { computed, nextTick, onMounted, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError, type MadeInvitation, type Roles } from '../api'
import { errorText, formatMoment, t } from '../text'
import { useAction } from '../useLoad'
import RoleFields from './RoleFields.vue'

/** Makes an invitation, and then shows its link, which is told only once. */
const { organization } = defineProps<{ organization: string }>()
const emit = defineEmits<{ close: []; made: [] }>()

const id = useId()
const dialog = useTemplateRef<HTMLDialogElement>('dialog')
const field = useTemplateRef<HTMLInputElement>('field')
const address = useTemplateRef<HTMLInputElement>('address')
const name = ref('')
const roles = ref<Roles>({ treasurer: false, administrator: false })
const made = ref<MadeInvitation>()
const { busy, error, run } = useAction()
const wrongName = computed(
  () => error.value instanceof ApiError && ['required', 'too_long'].includes(error.value.code),
)
const copied = ref<'yes' | 'no'>()

onMounted(() => dialog.value?.showModal())

/** Not while a change is under way, whose outcome is told here. Some browsers close it even so. */
function closed() {
  if (busy.value) dialog.value?.showModal()
  else emit('close')
}
function cancel() {
  if (!busy.value) dialog.value?.close()
}

async function make() {
  const body = { name: name.value, ...roles.value }
  const ok = await run(async () => {
    made.value = await api.post<MadeInvitation>(
      `/api/organizations/${organization}/invitations`,
      body,
    )
  })
  await nextTick()
  if (!ok) {
    if (wrongName.value) field.value?.focus()
    return
  }
  emit('made')
  address.value?.focus()
  address.value?.select()
}

async function copy() {
  copied.value = undefined
  try {
    await navigator.clipboard.writeText(made.value?.url ?? '')
    copied.value = 'yes'
  } catch {
    copied.value = 'no'
    address.value?.select()
  }
}
</script>

<template>
  <dialog
    ref="dialog"
    :aria-labelledby="`${id}-heading`"
    @cancel="busy && $event.preventDefault()"
    @close="closed"
  >
    <form v-if="!made" class="stack" novalidate @submit.prevent="make">
      <h2 :id="`${id}-heading`">{{ t.inviteTitle }}</h2>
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
      <RoleFields v-model="roles" />
      <div class="actions">
        <button type="button" class="btn" :aria-disabled="busy" @click="cancel">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn primary" :aria-disabled="busy">{{ t.makeLink }}</button>
      </div>
    </form>
    <div v-else class="stack">
      <h2 :id="`${id}-heading`">{{ t.linkMade(name.trim()) }}</h2>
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
      <p class="notice">{{ t.linkOnce }}</p>
      <div class="actions">
        <button type="button" class="btn primary" @click="dialog?.close()">{{ t.close }}</button>
      </div>
    </div>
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
