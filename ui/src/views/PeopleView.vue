<script setup lang="ts">
import { computed, nextTick, ref, useId, useTemplateRef, watchEffect } from 'vue'

import { api, type Invitation, type People, type Person, type Used } from '../api'
import InviteDialog from '../components/InviteDialog.vue'
import LoadFailed from '../components/LoadFailed.vue'
import MemberDialog from '../components/MemberDialog.vue'
import RenameDialog from '../components/RenameDialog.vue'
import { formatSize } from '../files'
import { followFocus } from '../focus'
import { providerLabel, useMe, useOrganization, type Me, type SignInOption } from '../session'
import { errorText, formatMoment, rolesText, t } from '../text'
import { useAction, useLoad } from '../useLoad'
import NotFoundView from './NotFoundView.vue'

/** Who has access, for administrators: to invite and remove people, and to say what each may do. */
const me = useMe()
const organization = useOrganization()
const { id: own, administrator } = organization ?? { id: '', administrator: false }
const path = `/api/organizations/${own}`
const id = useId()
const { data, error, reload } = useLoad(
  () => null,
  async () => {
    if (!administrator) return undefined
    const [people, options] = await Promise.all([
      api.get<People>(`${path}/people`),
      api.get<SignInOption[]>('/auth/providers'),
    ])
    return { ...people, options }
  },
)
/** On its own, as the rest is of use without it. */
const { data: used, error: usedError } = useLoad(
  () => null,
  () => (administrator ? api.get<Used>(`${path}/storage`) : Promise.resolve(undefined)),
)
followFocus(() => data.value !== undefined || !administrator)
const { busy, error: withdrawError, run } = useAction()
/** What was done last. */
const done = ref<() => string>()
const inviteButton = useTemplateRef<HTMLButtonElement>('inviteButton')
const inviting = ref(false)
const renaming = ref(false)
const changing = ref<Person>()
watchEffect(() => {
  if (administrator) document.title = `${t.people} - ${t.app}`
})

const oneAdministrator = computed(() => {
  const members = data.value?.members ?? []
  return members.length > 1 && members.filter((each) => each.administrator).length === 1
})

const optionOf = (person: Person) => data.value?.options.find((each) => each.id === person.provider)
/** Who signed in how, where there is more than one way. */
const provider = (person: Person) =>
  (data.value?.options.length ?? 0) < 2 && optionOf(person)
    ? ''
    : providerLabel(person.provider, optionOf(person))
/** The email, marked if the sign-in service did not vouch for it. */
const email = (person: Person) =>
  person.email === null || person.emailVerified
    ? (person.email ?? '')
    : `${person.email} (${t.notVerified})`

const details = (person: Person) =>
  [
    email(person),
    provider(person),
    // Not where it only says the same again.
    person.invitedAs === null || person.invitedAs === person.name
      ? ''
      : t.invitedAs(person.invitedAs),
    person.byServer ? t.byServer : '',
    t.joined(formatMoment(person.joinedAt)),
    t.lastSignIn(formatMoment(person.lastSignIn)),
  ].filter(Boolean)
const detailsOf = (invitation: Invitation) => {
  const date = formatMoment(invitation.expiresAt)
  return [t.invitedBy(invitation.invitedBy), invitation.expired ? t.expired(date) : t.expires(date)]
}

function invite() {
  done.value = undefined
  withdrawError.value = undefined
  inviting.value = true
}

function startChange(person: Person) {
  done.value = undefined
  withdrawError.value = undefined
  changing.value = person
}

/** Tells of a change to someone. One's own changes what else one is shown, which is loaded anew. */
async function changed(person: Person, told: 'changed' | 'removed') {
  if (person.id === me.id) {
    window.location.assign(told === 'removed' ? '/' : `/${own}/`)
    return
  }
  done.value = () => t[told](person.name)
  await reload()
}

/** Back to who it was about; or, if they are gone, to where the page starts. */
async function stopChange() {
  changing.value = undefined
  await nextTick()
  if (document.activeElement === document.body) inviteButton.value?.focus()
}

async function removed(person: Person) {
  await changed(person, 'removed')
  await nextTick()
  inviteButton.value?.focus()
}

function startRename() {
  done.value = undefined
  renaming.value = true
}
async function renamed(name: string) {
  if (organization) organization.name = name
  done.value = () => t.renamed
  await reload()
}

async function lookUpName() {
  // It is told of the next time the page is loaded, if not now.
  const [now] = await Promise.all([api.get<Me>('/api/me').catch(() => undefined), reload()])
  const found = now?.organizations.find((each) => each.id === own)
  if (organization && found) organization.name = found.name
}

async function withdraw(invitation: Invitation) {
  done.value = undefined
  const ok = await run(() => api.delete(`${path}/invitations/${invitation.id}`))
  // Also as it was used or withdrawn meanwhile.
  await reload()
  if (ok) done.value = () => t.withdrawn(invitation.name)
  await nextTick()
  inviteButton.value?.focus()
}
</script>

<template>
  <NotFoundView v-if="!administrator" />
  <LoadFailed v-else-if="!data && error" :error="error" @retry="reload" />
  <main v-else-if="data" id="main" class="page narrow" tabindex="-1">
    <div class="head">
      <h1>{{ t.people }}</h1>
      <button ref="inviteButton" type="button" class="btn primary" @click="invite">
        {{ t.invite }}
      </button>
    </div>
    <div class="stack">
      <p class="quiet">{{ t.peopleAbout }}</p>
      <p v-if="withdrawError" class="notice bad" role="alert">{{ errorText(withdrawError) }}</p>
      <!-- Always there, as what is put in what has just been shown may not be read out. -->
      <p :class="done ? 'notice' : 'sr-only'" role="status">{{ done?.() }}</p>
      <section :aria-labelledby="`${id}-members`">
        <h2 :id="`${id}-members`">{{ t.withAccess }} ({{ data.members.length }})</h2>
        <ul class="list">
          <li v-for="person in data.members" :key="person.id">
            <div class="who">
              <p class="name">
                {{ person.name }}
                <span v-if="person.id === me.id" class="quiet">({{ t.you }})</span>
              </p>
              <p class="small">{{ rolesText(person) }}</p>
              <p class="small quiet">
                <span v-for="(text, index) in details(person)" :key="index" class="detail">
                  {{ text }}
                </span>
              </p>
            </div>
            <button
              type="button"
              class="btn small"
              :aria-label="t.changeWho(person.name)"
              @click="startChange(person)"
            >
              {{ t.change }}
            </button>
          </li>
        </ul>
        <p v-if="data.members.length === 1" class="notice below">{{ t.inviteFirst }}</p>
        <p v-else-if="oneAdministrator" class="notice below">{{ t.oneAdministrator }}</p>
      </section>
      <section :aria-labelledby="`${id}-invitations`">
        <h2 :id="`${id}-invitations`">{{ t.invitations }} ({{ data.invitations.length }})</h2>
        <p v-if="data.invitations.length === 0" class="empty">{{ t.noInvitations }}</p>
        <ul v-else class="list">
          <li v-for="invitation in data.invitations" :key="invitation.id">
            <div class="who">
              <p class="name">{{ invitation.name }}</p>
              <p class="small">{{ rolesText(invitation) }}</p>
              <p class="small quiet">
                <span v-for="text in detailsOf(invitation)" :key="text" class="detail">
                  {{ text }}
                </span>
              </p>
            </div>
            <button
              type="button"
              class="btn small"
              :aria-disabled="busy"
              :aria-label="t.withdrawWho(invitation.name)"
              @click="!busy && withdraw(invitation)"
            >
              {{ t.withdraw }}
            </button>
          </li>
        </ul>
      </section>
      <section v-if="organization" :aria-labelledby="`${id}-name`">
        <h2 :id="`${id}-name`">{{ t.setUp.name }}</h2>
        <ul class="list">
          <li>
            <div class="who">
              <p class="name">{{ organization.name }}</p>
              <p v-if="data.renamed" class="small quiet">
                {{
                  t.renamedBy(
                    data.renamed.was,
                    data.renamed.by,
                    data.renamed.operator,
                    formatMoment(data.renamed.at),
                  )
                }}
              </p>
            </div>
            <button type="button" class="btn small" :aria-label="t.rename" @click="startRename">
              {{ t.change }}
            </button>
          </li>
        </ul>
      </section>
      <section v-if="used || usedError" :aria-labelledby="`${id}-storage`">
        <h2 :id="`${id}-storage`">{{ t.organizations.storage }}</h2>
        <p v-if="!used" class="notice bad">{{ errorText(usedError) }}</p>
        <ul v-else class="list">
          <li>
            <span>{{ t.organizations.receipts(used.receipts) }}</span>
            <span v-if="used.receipts > 0">
              {{ formatSize(used.bytes, t.locale) }}
            </span>
          </li>
        </ul>
        <p class="hint below">{{ t.organizations.storageOwnHint }}</p>
      </section>
    </div>
    <RenameDialog
      v-if="renaming && organization"
      :organization="organization"
      @renamed="renamed"
      @unsure="lookUpName"
      @close="renaming = false"
    />
    <InviteDialog
      v-if="inviting"
      :organization="own"
      :first="null"
      @made="reload"
      @close="inviting = false"
    />
    <MemberDialog
      v-if="changing"
      :organization="own"
      :person="changing"
      :self="changing.id === me.id"
      @changed="changed(changing, 'changed')"
      @removed="removed(changing)"
      @stale="reload"
      @close="stopChange"
    />
  </main>
</template>

<style scoped>
h2 {
  margin-bottom: 12px;
}

.below {
  margin-top: 12px;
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

/* The buttons stay beside what is told of someone, however long, while there is room. */
li > :not(.who) {
  flex: none;
}

.name {
  font-weight: 600;
  overflow-wrap: anywhere;
}

/* Each is broken between lines only if it is too long for one, as a long email. */
.detail {
  display: inline-block;
  max-width: 100%;
  overflow-wrap: anywhere;
}

.detail:not(:last-child)::after {
  content: '\a0·\a0';
}
</style>
