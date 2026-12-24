import { createApp, reactive, type Component } from 'vue'

import { api, ApiError, type Offer } from './api'
import App from './App.vue'
import InvitationPage from './components/InvitationPage.vue'
import NoticePage from './components/NoticePage.vue'
import SignInPage from './components/SignInPage.vue'
import { makeRouter } from './router'
import {
  invitationGone,
  invitationOf,
  ME,
  ORGANIZATION,
  placeOf,
  signedOutNotice,
  signInUrl,
  type Me,
  type Notice,
  type SignInOption,
} from './session'
import { restoreLanguage, setLanguage, t } from './text'
import '@fontsource-variable/inter/wght.css'
import './style.css'

/** A page of its own, rather than the app. */
function show(title: string, page: Component, props: Record<string, unknown>) {
  document.title = `${title} - ${t.app}`
  createApp(page, props).mount('#app')
}

const tell = (notice: Notice) => {
  show(notice.title, NoticePage, { notice })
}

/** The page of an invitation, for who has its link and has yet to sign in. */
async function invite(token: string) {
  const [offer, options] = await Promise.all([
    api.get<Offer>(`/auth/invitations/${encodeURIComponent(token)}`).catch((error: unknown) => {
      if (error instanceof ApiError && error.code === 'not_found') return undefined
      throw error
    }),
    api.get<SignInOption[]>('/auth/providers'),
  ])
  if (!offer) {
    tell(invitationGone())
    return
  }
  show(t.invitation.title(offer.organization), InvitationPage, { offer, options, token })
}

async function start() {
  restoreLanguage()
  const { pathname, search } = window.location
  if (pathname === '/signed-out') {
    tell(signedOutNotice(new URLSearchParams(search)))
    return
  }
  const invitation = invitationOf(pathname)
  if (invitation !== undefined) {
    await invite(invitation)
    return
  }
  if (pathname === '/sign-in') {
    // Where more than one provider is configured: the server sends who signs in here.
    const query = new URLSearchParams(search)
    const options = await api.get<SignInOption[]>('/auth/providers')
    show(t.signIn.title, SignInPage, {
      options,
      returnTo: query.get('return_to') ?? '/',
      switchAccount: query.get('switch') === 'true',
    })
    return
  }
  let me: Me
  try {
    // An organization can get another name while it is shown.
    me = reactive(await api.get<Me>('/api/me'))
  } catch (error) {
    if (!(error instanceof ApiError) || error.status !== 401) throw error
    window.location.replace(signInUrl(pathname + search))
    return
  }
  setLanguage(me.language)
  const { organization, instead } = placeOf(pathname, me.organizations)
  if (instead) window.history.replaceState(window.history.state, '', instead + search)
  createApp(App)
    .provide(ME, me)
    .provide(ORGANIZATION, organization)
    .use(makeRouter(organization))
    .mount('#app')
}

start().catch((error: unknown) => {
  console.error(error)
  tell({
    title: t.noServer.title,
    text: t.noServer.text,
    link: { text: t.noServer.retry, href: window.location.pathname + window.location.search },
  })
})
