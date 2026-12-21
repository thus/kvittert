<script setup lang="ts">
import { nextTick, onMounted, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError, type Person, type Roles } from '../api'
import { errorText, t } from '../text'
import { useAction } from '../useLoad'
import RoleFields from './RoleFields.vue'

/** What someone may do, and taking their access away. */
const { organization, person, self } = defineProps<{
  organization: string
  person: Person
  /** Whether it is who is signed in. */
  self: boolean
}>()
const emit = defineEmits<{ close: []; changed: []; removed: []; stale: [] }>()

const id = useId()
const path = `/api/organizations/${organization}/members/${person.id}`
const dialog = useTemplateRef<HTMLDialogElement>('dialog')
const keep = useTemplateRef<HTMLButtonElement>('keep')
const roles = ref<Roles>({ treasurer: person.treasurer, administrator: person.administrator })
/** Whether one is asked about removing them. */
const removing = ref(false)
const { busy, error, run } = useAction()

onMounted(() => dialog.value?.showModal())

/** Not while a change is under way, whose outcome is told here. Some browsers close it even so. */
function closed() {
  if (busy.value) dialog.value?.showModal()
  else emit('close')
}
function cancel() {
  if (!busy.value) dialog.value?.close()
}

/** Makes a change. The list is out of date if they are not there. */
async function change(action: () => Promise<void>): Promise<boolean> {
  const ok = await run(action)
  if (error.value instanceof ApiError && error.value.status === 404) emit('stale')
  return ok
}

async function save() {
  if (await change(() => api.put(path, roles.value))) {
    emit('changed')
    dialog.value?.close()
  }
}

async function askToRemove() {
  error.value = undefined
  removing.value = true
  await nextTick()
  keep.value?.focus()
}

async function remove() {
  if (await change(() => api.delete(path))) {
    emit('removed')
    dialog.value?.close()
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
    <form v-if="!removing" class="stack" @submit.prevent="save">
      <h2 :id="`${id}-heading`">{{ t.changeWho(person.name) }}</h2>
      <p v-if="error" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <RoleFields v-model="roles" />
      <p v-if="person.administrator && !roles.administrator" class="notice">
        {{ t.losesInvitations }}
      </p>
      <div class="actions">
        <button type="button" class="btn danger apart" @click="askToRemove">{{ t.remove }}</button>
        <button type="button" class="btn" :aria-disabled="busy" @click="cancel">
          {{ t.cancel }}
        </button>
        <button type="submit" class="btn primary" :aria-disabled="busy">{{ t.save }}</button>
      </div>
    </form>
    <div v-else class="stack">
      <h2 :id="`${id}-heading`">{{ t.removeTitle(person.name) }}</h2>
      <p v-if="error" class="notice bad" role="alert">{{ errorText(error) }}</p>
      <p>{{ self ? t.removeYourself : t.removeText }}</p>
      <div class="actions">
        <button ref="keep" type="button" class="btn" :aria-disabled="busy" @click="cancel">
          {{ t.cancel }}
        </button>
        <button type="button" class="btn danger" :aria-disabled="busy" @click="remove">
          {{ t.remove }}
        </button>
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

.apart {
  margin-right: auto;
}
</style>
