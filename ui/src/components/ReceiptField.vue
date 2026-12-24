<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, useId, useTemplateRef } from 'vue'

import { api, ApiError } from '../api'
import { usePath, type Receipt } from '../books'
import { ACCEPT, MAX_BYTES } from '../files'
import { errorText, t } from '../text'
import ReceiptList from './ReceiptList.vue'

/** Files chosen, photographed, dropped anywhere on the page or pasted, which are uploaded at once. */
const { label = '', brief } = defineProps<{
  label?: string
  /** Where there seldom is any: only a button until there is. */
  brief?: boolean
}>()
const receipts = defineModel<Receipt[]>({ required: true })
const id = useId()
const path = usePath()
const input = useTemplateRef<HTMLInputElement>('input')
const button = useTemplateRef<HTMLButtonElement>('button')
/** The names of those under way, in turn. */
const waiting = ref<string[]>([])
const failures = ref<(() => string)[]>([])
let failed = 0
let last = Promise.resolve()

function add(files: Iterable<File>) {
  if (waiting.value.length === 0) failures.value = []
  for (const file of files) {
    waiting.value.push(file.name)
    // One at a time, for them to stay in order.
    last = last.then(async () => {
      try {
        const name = encodeURIComponent(file.name || t.entry.receipts)
        // Some browsers say only that the server is gone, as it refuses the rest.
        if (file.size > MAX_BYTES) throw new ApiError(413, 'too_large')
        const receipt = await api.post<Receipt>(`${path}/receipts?name=${name}`, file)
        receipts.value = [...receipts.value, receipt]
      } catch (error) {
        failed++
        failures.value.push(() => t.entry.notUploaded(file.name, errorText(error)))
      } finally {
        waiting.value.shift()
      }
    })
  }
}

function choose() {
  add([...(input.value?.files ?? [])])
  // For the same one to be chosen again.
  if (input.value) input.value.value = ''
}

function remove(receipt: Receipt) {
  receipts.value = receipts.value.filter((each) => each !== receipt)
  button.value?.focus()
}

function paste(event: ClipboardEvent) {
  const files = [...(event.clipboardData?.files ?? [])]
  // Office programs have a picture of the text they copy beside it, and some systems the name of
  // the file.
  const text = event.clipboardData?.getData('text/plain') ?? ''
  if (files.length === 0 || (text && !files.some((file) => text.includes(file.name)))) return
  event.preventDefault()
  add(files)
}
const dragsFiles = (event: DragEvent) => event.dataTransfer?.types.includes('Files') === true
/** The browser would else leave the page for the file. */
function over(event: DragEvent) {
  if (dragsFiles(event)) event.preventDefault()
}
function drop(event: DragEvent) {
  if (!dragsFiles(event)) return
  event.preventDefault()
  add([...(event.dataTransfer?.files ?? [])])
}
onMounted(() => {
  window.addEventListener('paste', paste)
  window.addEventListener('dragover', over)
  window.addEventListener('drop', drop)
})
onUnmounted(() => {
  window.removeEventListener('paste', paste)
  window.removeEventListener('dragover', over)
  window.removeEventListener('drop', drop)
})

const small = computed(
  () =>
    brief &&
    receipts.value.length === 0 &&
    waiting.value.length === 0 &&
    failures.value.length === 0,
)

/** Whether some are under way. */
const uploading = () => waiting.value.length > 0
/** Waits for those under way, also those added meanwhile. Whether they all came. */
async function settled(): Promise<boolean> {
  const before = failed
  while (uploading()) await last
  return failed === before
}
defineExpose({ settled, uploading })
</script>

<template>
  <div class="receipts" :class="{ brief: small }" role="group" :aria-labelledby="`${id}-label`">
    <p :id="`${id}-label`" class="label" :class="{ 'sr-only': small }">
      {{ label || t.entry.receipts }}
    </p>
    <p :id="`${id}-hint`" class="hint" :class="{ 'sr-only': small }">{{ t.entry.receiptsHint }}</p>
    <ReceiptList v-if="receipts.length > 0" :receipts="receipts" removable @remove="remove" />
    <p v-for="(failure, index) in failures" :key="index" class="field-error small" role="alert">
      {{ failure() }}
    </p>
    <p role="status" :class="waiting.length > 0 ? 'small' : 'sr-only'">
      {{ waiting[0] === undefined ? '' : t.entry.uploading(waiting[0]) }}
    </p>
    <input ref="input" type="file" hidden multiple :accept="ACCEPT" @change="choose" />
    <div>
      <button
        ref="button"
        type="button"
        class="btn"
        :class="{ small }"
        :aria-describedby="`${id}-hint`"
        @click="input?.click()"
      >
        {{ small ? t.entry.moreReceipts : t.entry.addReceipts }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.receipts {
  display: grid;
  gap: 8px;
  padding: 16px;
  border: 1px dashed var(--line-strong);
  border-radius: var(--radius);
}

.receipts.brief {
  position: relative;
  padding: 0;
  border: 0;
}

.label + .hint {
  margin-top: -4px;
}
</style>
