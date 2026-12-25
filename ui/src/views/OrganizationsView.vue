<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef, watchEffect } from 'vue'
import { useRoute } from 'vue-router'

import { api, type Storage, type WaitingOrganization } from '../api'
import InviteDialog from '../components/InviteDialog.vue'
import LoadFailed from '../components/LoadFailed.vue'
import OrganizationDialog from '../components/OrganizationDialog.vue'
import RenameDialog from '../components/RenameDialog.vue'
import { formatSize } from '../files'
import { followFocus } from '../focus'
import { useMe, type Me } from '../session'
import { errorText, formatMoment, rolesText, t } from '../text'
import { useAction, useLoad } from '../useLoad'
import SetUpView from './SetUpView.vue'

/**
 * The organizations one has access to. For who may make them, also those that nobody has come to,
 * and how much room the others take.
 */
const me = useMe()
const id = useId()
/** Who has none begins by making their own. */
const beginning = useRoute().path === '/' && me.operator && me.organizations.length === 0
const { data, error, reload } = useLoad(
  () => null,
  () =>
    me.operator && !beginning
      ? api.get<WaitingOrganization[]>('/api/organizations')
      : Promise.resolve([]),
)
/** On its own, as the rest is of use without it. */
const {
  data: storage,
  error: storageError,
  reload: reloadStorage,
} = useLoad(
  () => null,
  () => (me.operator && !beginning ? api.get<Storage>('/api/storage') : Promise.resolve(undefined)),
)
if (!beginning) {
  followFocus(() => data.value !== undefined)
  watchEffect(() => {
    document.title = `${t.organizations.all} - ${t.app}`
  })
}
const { busy, error: withdrawError, run } = useAction()
const making = ref(false)
const renewing = ref<WaitingOrganization>()
const renaming = ref<{ id: string; name: string }>()
/** What was done last. */
const done = ref<() => string>()
const makeButton = useTemplateRef<HTMLButtonElement>('makeButton')
const waiting = computed(() => data.value ?? [])

const details = ({ invited, expiresAt, expired }: WaitingOrganization) =>
  invited === null || expiresAt === null
    ? t.organizations.noLink
    : `${t.organizations.invited(invited)} · ${(expired ? t.expired : t.expires)(formatMoment(expiresAt))}`

const detailsOf = ({ madeAt, receipts, bytes }: Storage['organizations'][number]) => [
  t.organizations.made(formatMoment(madeAt)),
  t.organizations.receipts(receipts),
  ...(receipts > 0 ? [formatSize(bytes, t.locale)] : []),
]

function startRename({ id, name }: { id: string; name: string }) {
  done.value = undefined
  withdrawError.value = undefined
  renaming.value = { id, name }
}

/** Has the name of `id` be `name` wherever it is shown, before it is asked for. */
function setName(id: string, name: string) {
  const named = <T extends { id: string; name: string }>(each: T): T =>
    each.id === id ? { ...each, name } : each
  data.value = data.value?.map(named)
  if (storage.value) {
    const organizations = storage.value.organizations.map(named)
    storage.value = { ...storage.value, organizations }
  }
  const own = me.organizations.find((each) => each.id === id)
  if (own) own.name = name
}

/** Shows the names as they are, also where one is a member, and stays at the one of `id`. */
async function lookUpNames(id: string) {
  const [now] = await Promise.all([
    api.get<Me>('/api/me').catch(() => undefined),
    reload(),
    reloadStorage(),
  ])
  for (const each of me.organizations) {
    each.name = now?.organizations.find((one) => one.id === each.id)?.name ?? each.name
  }
  await nextTick()
  // It is lost as the row is moved or gone.
  if (document.activeElement !== document.body) return
  const button = document.querySelector<HTMLElement>(`[data-rename="${id}"]`)
  ;(button ?? makeButton.value)?.focus()
}

async function renamed(id: string, name: string) {
  done.value = () => t.renamed
  setName(id, name)
  await lookUpNames(id)
}

function begin(what?: WaitingOrganization) {
  done.value = undefined
  withdrawError.value = undefined
  if (what) renewing.value = what
  else making.value = true
}

async function withdraw({ id, name }: WaitingOrganization) {
  done.value = undefined
  const ok = await run(() => api.delete(`/api/organizations/${id}`))
  // Also as someone has come to it meanwhile.
  await reload()
  if (ok) done.value = () => t.setting.deleted(name)
  await nextTick()
  makeButton.value?.focus()
}
</script>

<template>
  <SetUpView v-if="beginning" />
  <LoadFailed v-else-if="!data && error" :error="error" @retry="reload" />
  <main v-else-if="data" id="main" class="page narrow" tabindex="-1">
    <div class="head">
      <h1>{{ t.organizations.all }}</h1>
      <button
        v-if="me.operator"
        ref="makeButton"
        type="button"
        class="btn primary"
        @click="begin()"
      >
        {{ t.organizations.make }}
      </button>
    </div>
    <div class="stack">
      <p v-if="withdrawError" class="notice bad" role="alert">{{ errorText(withdrawError) }}</p>
      <p :class="done ? 'notice' : 'sr-only'" role="status">{{ done?.() }}</p>
      <p v-if="me.organizations.length === 0" class="empty">{{ t.organizations.none }}</p>
      <ul v-else class="list" :aria-label="t.organizations.all">
        <li v-for="each in me.organizations" :key="each.id">
          <!-- Not of the router, as the page is loaded anew. -->
          <a :href="`/${each.id}/`" class="name">{{ each.name }}</a>
          <span class="small quiet">{{ rolesText(each) }}</span>
        </li>
      </ul>
      <section v-if="waiting.length > 0" class="stack tight" :aria-labelledby="`${id}-waiting`">
        <h2 :id="`${id}-waiting`">{{ t.organizations.waiting }}</h2>
        <p class="hint">{{ t.organizations.waitingHint }}</p>
        <ul class="list">
          <li v-for="each in waiting" :key="each.id">
            <div class="who">
              <p class="name">{{ each.name }}</p>
              <p class="small quiet">{{ details(each) }}</p>
            </div>
            <div class="do">
              <button
                type="button"
                class="btn small"
                :data-rename="each.id"
                :aria-label="t.renameWhich(each.name)"
                @click="startRename(each)"
              >
                {{ t.change }}
              </button>
              <button
                type="button"
                class="btn small"
                :aria-label="t.organizations.newLinkTo(each.name)"
                @click="begin(each)"
              >
                {{ t.organizations.newLink }}
              </button>
              <button
                type="button"
                class="btn small"
                :aria-disabled="busy"
                :aria-label="t.organizations.withdraw(each.name)"
                @click="!busy && withdraw(each)"
              >
                {{ t.setting.delete }}
              </button>
            </div>
          </li>
        </ul>
      </section>
      <section
        v-if="storage || storageError"
        class="stack tight"
        :aria-labelledby="`${id}-storage`"
      >
        <h2 :id="`${id}-storage`">{{ t.organizations.inUse }}</h2>
        <p class="hint">{{ t.organizations.inUseHint }}</p>
        <p v-if="!storage" class="notice bad">{{ errorText(storageError) }}</p>
        <ul v-else-if="storage.organizations.length > 0" class="list">
          <li v-for="each in storage.organizations" :key="each.id" class="used">
            <div class="who">
              <p class="name">{{ each.name }}</p>
              <p class="small quiet">
                <span v-for="text in detailsOf(each)" :key="text" class="detail">{{ text }}</span>
              </p>
            </div>
            <button
              type="button"
              class="btn small"
              :data-rename="each.id"
              :aria-label="t.renameWhich(each.name)"
              @click="startRename(each)"
            >
              {{ t.change }}
            </button>
          </li>
        </ul>
        <p v-if="storage" class="small quiet">
          {{ t.organizations.database(formatSize(storage.database, t.locale)) }}
        </p>
      </section>
    </div>
    <OrganizationDialog v-if="making" @made="reload" @close="making = false" />
    <RenameDialog
      v-if="renaming"
      :organization="renaming"
      @renamed="renamed(renaming.id, $event)"
      @unsure="lookUpNames(renaming.id)"
      @close="renaming = undefined"
    />
    <InviteDialog
      v-if="renewing"
      :organization="renewing.id"
      :first="renewing.invited ?? ''"
      @made="reload"
      @close="renewing = undefined"
    />
  </main>
</template>

<style scoped>
.tight {
  gap: 8px;
}

li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 16px;
  padding: 14px 20px;
}

.who {
  display: grid;
  flex: 1 1 16rem;
  gap: 2px;
  min-width: 0;
}

.name {
  min-width: 0;
  font-weight: 600;
  overflow-wrap: anywhere;
}

/* The button stays beside the name on phones. */
.used {
  flex-wrap: nowrap;
}

.used > .btn {
  flex: none;
}

/* Each is broken between lines only as a whole. */
.detail {
  display: inline-block;
}

.detail:not(:last-child)::after {
  content: '\a0·\a0';
}

.do {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
