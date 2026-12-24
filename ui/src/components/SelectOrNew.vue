<script setup lang="ts">
import { computed, onUnmounted, ref, shallowRef, useTemplateRef } from 'vue'

import { useBooks, type Activity, type Category, type Item } from '../books'
import { t } from '../text'
import { making as makingAny } from '../unsaved'
import ItemDialog from './ItemDialog.vue'

type Kind = Exclude<Item, { of: 'accounts' }>
/**
 * Chooses a category or an activity among the options of the slot, or makes a new one of `kinds`,
 * which then is the one chosen. Attributes are those of the select.
 */
defineOptions({ inheritAttrs: false })
const { id, kinds } = defineProps<{ id: string; kinds: Kind[] }>()
const chosen = defineModel<string>({ required: true })
const emit = defineEmits<{ made: [] }>()

const { data: books, reload } = useBooks()
const select = useTemplateRef<HTMLSelectElement>('select')
const making = ref<Kind>()
const made = shallowRef<Category | Activity>()

/** What stands for each of `kinds`, which no ID is like. */
const valueOf = (kind: Kind) => (kind.of === 'categories' ? `new ${kind.kind}` : 'new')
const nameOf = (kind: Kind) =>
  kind.of === 'categories' ? t.setting.newCategory[kind.kind] : t.activity.new
const picked = computed({
  get: () => chosen.value,
  set(value) {
    const kind = kinds.find((each) => valueOf(each) === value)
    if (!kind) {
      chosen.value = value
      return
    }
    if (!passing) make(kind)
  },
})

/** While a key changes what is chosen in a list that is not open, and one may be on the way past. */
let passing = false
function pressed(event: KeyboardEvent) {
  const kind = kinds.find((each) => valueOf(each) === select.value?.value)
  if (event.key === 'Enter' && kind) {
    event.preventDefault()
    make(kind)
    return
  }
  passing = true
  setTimeout(() => (passing = false))
}
/** What was chosen stays so until there is another. */
function restore() {
  if (select.value) select.value.value = chosen.value
}
function make(kind: Kind) {
  making.value = kind
  makingAny.value = true
  restore()
}
onUnmounted(() => {
  if (making.value) makingAny.value = false
})

function saved(item?: Category | Activity) {
  made.value = item
  // It can be chosen also if the accounts are not loaded again.
  if (item && books.value) {
    const { categories, activities } = books.value
    books.value =
      'number' in item
        ? { ...books.value, categories: [...categories, item] }
        : { ...books.value, activities: [...activities, item] }
  }
  void reload()
}
/** Not before the dialog is closed, as nothing else can have the focus until then. */
function closed() {
  making.value = undefined
  select.value?.focus()
  if (made.value) {
    chosen.value = made.value.id
    made.value = undefined
    emit('made')
  }
  makingAny.value = false
}
</script>

<template>
  <select :id="id" ref="select" v-model="picked" v-bind="$attrs" @keydown="pressed" @blur="restore">
    <slot />
    <option v-for="kind in kinds" :key="valueOf(kind)" :value="valueOf(kind)">
      + {{ nameOf(kind) }}
    </option>
  </select>
  <!-- Not within the form around, which would be sent with its. -->
  <Teleport to="body">
    <ItemDialog v-if="making" :what="making" @saved="saved" @close="closed" />
  </Teleport>
</template>
