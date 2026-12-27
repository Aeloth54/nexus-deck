<script lang="ts">
  import { tr } from '../tr'
  import { pc, toast } from '../link.svelte'
  import Ai from './Ai.svelte'
  import Calendars, { type Connected } from './Calendars.svelte'
  import { openMenu } from './context.svelte'
  import Modal from './Modal.svelte'
  import { api, go, pageNames, studio } from './store.svelte'

  type Id = 'home' | 'spotify' | 'phone' | 'obs' | 'calendar' | 'ai'
  interface Link { state: 'off' | 'connecting' | 'connected' | 'failed'; why?: string }
  interface Status {
    home: { link: Link; url: string | null; token: boolean }
    spotify: { user: string | null; client: string | null; back: string }
    obs: { link: Link; host: string | null; password: boolean }
    phone: { link: Link; host: string | null; password: boolean; here: string[]; app: boolean }
    calendars: Connected[]
    ai: { on: boolean; acts: boolean; edits: boolean }
  }
  interface Field { key: string; label: string; now: string | null; secret?: boolean; saved?: boolean; hint?: string }
  interface Service { id: Id; name: string; icon: string; link: Link; on: boolean; about: string; fields: Field[]; steps: string[] }

  let s = $state<Status | null>(null)
  /** The switches of the AI are changed here: the answer to an earlier question must not undo them. */
  const read = () => api<Status>('links').then((n) => (s = { ...n, ai: s?.ai ?? n.ai }), () => {})
  $effect(() => {
    read().then(() => {
      // About the phone something is known only by asking.
      if (s?.phone.password && s.phone.link.state === 'off') api('links/test', 'POST', { service: 'phone' }).then(read, read)
    })
    const timer = setInterval(read, 2000)
    return () => clearInterval(timer)
  })

  const services = $derived.by((): Service[] => {
    if (!s) return []
    const { home, spotify, phone, obs, calendars, ai } = s
    const states = calendars.map((c) => c.link.state)
    const worst = (['failed', 'connecting', 'connected'] as const).find((x) => states.includes(x)) ?? 'off'
    return [
      {
        id: 'home', name: 'Home Assistant', icon: 'fa-solid fa-house-signal', link: home.link, on: !!home.url && home.token, about: home.url ?? '',
        fields: [
          { key: 'home_url', label: tr('Address'), now: home.url, hint: 'homeassistant.local:8123' },
          { key: 'home_token', label: tr('Access token'), now: null, secret: true, saved: home.token },
        ],
        steps: [tr('In Home Assistant open your profile, then Security.'), tr('At the bottom, create a long-lived access token.'), tr('Copy it and paste it here: Home Assistant shows it only once.')],
      },
      { id: 'calendar', name: tr('Calendars'), icon: 'fa-solid fa-calendar-days', link: { state: worst }, on: !!calendars.length, about: '', fields: [], steps: [] },
      { id: 'ai', name: tr('AI'), icon: 'fa-solid fa-robot', link: { state: ai.on ? 'connected' : 'off' }, on: ai.on, about: '', fields: [], steps: [] },
      {
        id: 'spotify', name: 'Spotify', icon: 'fa-brands fa-spotify', link: { state: spotify.user ? 'connected' : 'off' }, on: !!spotify.user, about: `Account: ${spotify.user}`,
        fields: [{ key: 'spotify_client', label: 'Client ID', now: spotify.client }],
        steps: [tr('Open the Spotify apps page and create yours, or choose the one you have.'), tr('Add this address to the Redirect URIs:'), tr('Copy the Client ID here, press Connect and sign in in the browser.')],
      },
      {
        id: 'phone', name: tr('Phone'), icon: 'fa-solid fa-mobile-screen', link: phone.app || phone.password ? phone.link : { state: 'off' }, on: phone.app || phone.password, about: phone.app ? tr('Nexus app connected') : (phone.host ?? tr('Address not known yet')),
        fields: [
          { key: 'phone_host', label: tr('Address'), now: phone.host, hint: tr('filled in by the first phone that opens the deck') },
          { key: 'phone_password', label: tr('Remote Admin password'), now: null, secret: true, saved: phone.password },
        ],
        steps: [tr('With the Nexus app on the phone nothing else is needed: open it and it connects by itself.'), tr('With Fully Kiosk, open its settings, then Remote Administration.'), tr('Turn it on, choose a password and enter it here.')],
      },
      {
        id: 'obs', name: 'OBS', icon: 'fa-solid fa-video', link: obs.link, on: !!obs.host, about: obs.host ?? '',
        fields: [
          { key: 'obs_host', label: tr('Address'), now: obs.host ?? 'localhost' },
          { key: 'obs_password', label: 'Password', now: null, secret: true, saved: obs.password },
        ],
        steps: [tr('In OBS open Tools, then WebSocket Server Settings.'), tr('Enable the server and copy the password.'), tr('Paste it here, with OBS open.')],
      },
    ]
  })
  let picked = $state<Id>('home')
  const now = $derived(services.find((x) => x.id === picked))
  const dot = (x: Service) => (x.link.state === 'connected' ? 'good' : x.link.state === 'off' && !x.on ? 'off' : 'warn')
  const say = (x: Service) => ({ off: x.id === 'ai' ? tr('Off#ai') : x.on ? tr('Not tested') : tr('Not connected'), connecting: tr('Connecting…'), connected: x.id === 'ai' ? tr('On#ai') : x.id === 'phone' ? tr('Responding') : tr('Connected'), failed: tr('Not responding') })[x.link.state]

  // --- Where it's used
  interface Use { name: string; count: number; page: boolean }
  const phoneKeys = ['screen_on', 'screen_off']
  /** The actions of a service inside a button, long press and macros included. */
  function uses(value: any, id: Id): boolean {
    if (Array.isArray(value)) return value.some((v) => uses(v, id))
    if (!value || typeof value !== 'object') return false
    const kind = value.actionType || value.type
    const what = String(value.actionValue ?? value.value ?? '')
    const mine = {
      home: kind === 'home_assistant' || (value.elementType === 'category_volume' && String(value.widgetData ?? '').startsWith('ha:')),
      spotify: kind === 'system' && what.startsWith('spotify_'),
      phone: kind === 'system' && phoneKeys.includes(what),
      obs: kind === 'obs',
      calendar: value.elementType === 'calendar',
      ai: false,
    }[id]
    return mine || Object.entries(value).some(([k, v]) => k !== 'folder' && uses(v, id))
  }
  function count(buttons: any[] | undefined, id: Id): number {
    return (buttons ?? []).reduce((n, b) => n + (b ? +uses(b, id) + count(b.folder?.buttons, id) : 0), 0)
  }
  const used = $derived.by((): Use[] => {
    const c = studio.config
    if (!c) return []
    const pages = pageNames().map((name) => ({ name, count: count(c.pages[name].buttons, picked), page: true }))
    const profiles = c.game_profiles?.version === 2 ? (c.game_profiles.profiles ?? []) : []
    const games = profiles.map((p: any) => ({ name: tr('Games, profile {0}', p.name), count: [...(p.on_start ?? []), ...(p.on_end ?? [])].filter((a) => uses(a, picked)).length, page: false }))
    const faders = picked === 'home' ? (pc.faders?.faders ?? []).filter((f) => f.target.startsWith('ha:')).length : 0
    return [...pages, ...games, { name: tr('Faders'), count: faders, page: false }].filter((u) => u.count)
  })
  function visit(u: Use) {
    if (u.page) go(u.name)
    location.hash = u.page ? 'pages' : u.name === tr('Faders') ? 'audio' : 'games'
  }
  const things = (u: Use) => (u.page ? (u.count === 1 ? tr('1 button') : tr('{0} buttons', u.count)) : u.name === tr('Faders') ? `${u.count}` : u.count === 1 ? tr('1 action') : tr('{0} actions', u.count))

  // --- Connecting and testing
  let editing = $state(false)
  let draft = $state<Record<string, string>>({})
  let busy = $state(false)
  let result = $state<{ good: boolean; text: string } | null>(null)
  let cutting = $state(false)
  const form = $derived(!!now && (editing || !now.on))

  function pick(id: Id, edit = false) {
    if (id !== picked || !edit) result = null
    picked = id
    editing = edit
    draft = {}
  }
  /** One thing at a time; the answer stays written in the panel. */
  async function work(done: string, job: () => Promise<unknown>) {
    const id = picked
    busy = true
    result = null
    let answer
    try {
      await job()
      answer = { good: true, text: done }
    } catch (e) {
      answer = { good: false, text: (e as Error).message }
    }
    busy = false
    await read()
    if (picked === id) result = answer
    return answer.good
  }
  const works = (x: Service) => ({ home: tr('Home Assistant is responding.'), spotify: tr('Spotify is responding.'), phone: tr('The phone is responding.'), obs: tr('OBS is responding.'), calendar: '', ai: '' })[x.id]
  const test = (x: Service) => work(works(x), () => api('links/test', 'POST', { service: x.id }))
  const screen = (on: boolean) => work(on ? tr('Screen turned on.') : tr('Screen turned off.'), () => api('phone/screen', 'POST', { on }))
  const open = (id: Id) => api('links/open', 'POST', { service: id }).catch((e) => toast(e.message))

  async function connect(e: SubmitEvent, x: Service) {
    e.preventDefault()
    const missing = x.fields.find((f) => !(draft[f.key] ?? f.now ?? '').trim() && !f.saved && !['phone_host', 'obs_password'].includes(f.key))
    if (missing) return void (result = { good: false, text: tr('Missing: {0}', missing.label) })
    const values = Object.fromEntries(x.fields.map((f) => [f.key, (draft[f.key] ?? (f.secret ? '' : (f.now ?? ''))).trim()]).filter(([, v]) => v))
    const spotify = x.id === 'spotify'
    const good = await work(spotify ? tr('Continue in the browser: when you finish, your account appears here.') : works(x), async () => {
      await api('links', 'PUT', values)
      await (spotify ? api('spotify', 'POST') : api('links/test', 'POST', { service: x.id }))
    })
    if (good) {
      draft = {}
      editing = false
    } else if (picked === x.id) editing = true
  }
  async function cut(x: Service) {
    cutting = false
    const empty: Record<string, object> = { home: { home_token: '' }, phone: { phone_password: '' }, obs: { obs_host: '', obs_password: '' } }
    const good = await work(tr('{0} is disconnected.', x.name), () => (x.id === 'spotify' ? api('spotify', 'DELETE') : api('links', 'PUT', empty[x.id])))
    if (good) editing = false
  }
  function context(e: MouseEvent, x: Service) {
    if (x.id === 'calendar' || x.id === 'ai') return openMenu(e, [{ icon: 'fa-solid fa-pen', name: tr('Edit'), run: () => pick(x.id) }])
    openMenu(e, [
      { icon: 'fa-solid fa-plug-circle-check', name: tr('Test'), off: !x.on || busy, run: () => { pick(x.id); test(x) } },
      ...(x.id === 'home' ? [{ icon: 'fa-solid fa-arrow-up-right-from-square', name: tr('Open in the browser'), off: !x.about, run: () => open('home') }] : []),
      null,
      { icon: 'fa-solid fa-pen', name: x.on ? tr('Edit') : tr('Connect'), run: () => pick(x.id, true) },
      { icon: 'fa-solid fa-link-slash', name: tr('Disconnect…'), bad: true, off: !x.on, run: () => { pick(x.id); cutting = true } },
    ])
  }
</script>

<section>
  <h1>{tr('Connections')}</h1>
  <div class="page">
    <div class="list">
      {#each services as x (x.id)}
        <button aria-pressed={x.id === picked} onclick={() => pick(x.id)} oncontextmenu={(e) => context(e, x)}>
          <i class={x.icon}></i>
          <span><b>{x.name}</b><small><span class="dot {dot(x)}"></span>{say(x)}</small></span>
        </button>
      {:else}<p role="status">{tr('Reading the connections…')}</p>{/each}
      <p>{tr('Passwords and keys stay on this PC, encrypted by Windows.')}</p>
    </div>
    {#if now}
      <article>
        <header><h2>{now.name}</h2><span class="state"><span class="dot {dot(now)}"></span>{say(now)}</span></header>
        {#if now.id === 'calendar'}<Calendars list={s!.calendars} home={!!s!.home.url && s!.home.token} {read} />
        {:else if now.id === 'ai'}<Ai bind:ai={s!.ai} />
        {:else if form}
          <ol>
            {#each now.steps as step, n (n)}
              <li>{step}{#if now.id === 'spotify' && n === 1}<code>{s?.spotify.back}</code>{/if}</li>
            {/each}
          </ol>
          {#if now.id === 'spotify'}<button class="out" onclick={() => open('spotify')}><i class="fa-solid fa-arrow-up-right-from-square"></i> {tr('Open the Spotify apps page')}</button>{/if}
          <form class="fields" onsubmit={(e) => connect(e, now)}>
            {#each now.fields as f (f.key)}
              <label for={f.key}>{f.label}</label>
              <input
                id={f.key} type={f.secret ? 'password' : 'text'} autocomplete="off" spellcheck="false" value={draft[f.key] ?? (f.secret ? '' : (f.now ?? ''))}
                placeholder={f.saved ? tr('Saved, type here to change it') : f.hint} oninput={(e) => (draft[f.key] = e.currentTarget.value)}
              />
              {#if f.key === 'phone_host' && s?.phone.here.length}
                <p>{tr('The deck is open now on:')} {#each s.phone.here as ip (ip)}<button type="button" class="quiet" onclick={() => (draft.phone_host = ip)}>{ip}</button>{/each}</p>
              {/if}
            {/each}
            <div class="row end">
              <button class="main" type="submit" disabled={busy}>{busy ? tr('One moment…') : tr('Connect')}</button>
              {#if now.on}<button type="button" onclick={() => pick(now.id)}>{tr('Cancel')}</button>{/if}
            </div>
          </form>
        {:else}
          <p>{now.about}</p>
          {#if now.link.state === 'failed' && !result}<p class="why" role="status">{now.link.why}</p>{/if}
          {#if now.id === 'phone'}
            {#if s?.phone.app}
              <p>{tr('When the PC is off the screen goes black: a tap turns it on, and so does the PC when it’s back. Change this on the phone: swipe from the top edge and open Settings.')}</p>
            {:else}
              <p>{tr('The Fully password goes only to this phone, even if its address changes. To use another one press Edit.')}</p>
              <p>{tr('Nexus turns on the screen when it starts and when the PC wakes up.')}</p>
            {/if}
            <div class="row"><button disabled={busy} onclick={() => screen(true)}>{tr('Turn on the screen')}</button><button disabled={busy} onclick={() => screen(false)}>{tr('Turn off the screen')}</button></div>
          {/if}
          <h3>{tr('Where you use it')}</h3>
          <div class="uses">
            {#each used as u (u.name)}
              <button onclick={() => visit(u)}><span>{u.name}</span><small>{things(u)}</small><i class="fa-solid fa-chevron-right"></i></button>
            {:else}<p>{now.id === 'phone' ? tr('No button turns the phone’s screen on or off.') : tr('On no button, for now.')}</p>{/each}
          </div>
          <div class="row end">
            <button disabled={busy} onclick={() => test(now)}>{busy ? tr('One moment…') : tr('Test')}</button>
            {#if now.id !== 'phone' || s?.phone.password}
              <button onclick={() => pick(now.id, true)}>{tr('Edit')}</button>
              <button class="quiet" onclick={() => (cutting = true)}>{tr('Disconnect…')}</button>
            {/if}
          </div>
        {/if}
        {#if result}<p class={result.good ? 'fine' : 'why'} role="status">{result.text}</p>{/if}
      </article>
    {/if}
  </div>
</section>

{#if cutting && now}
  <Modal small title={tr('Disconnect {0}?', now.name)} onclose={() => (cutting = false)}>
    {#if used.length}
      <p>{tr('What uses it stops working:')}</p>
      <ul>{#each used as u (u.name)}<li>{u.name}: {things(u)}</li>{/each}</ul>
      <p>{tr('Nothing is deleted: connect it again and everything is back.')}</p>
    {:else}<p>{tr('No button uses it.')}</p>{/if}
    {#if now.id !== 'spotify'}<p>{now.id === 'home' ? tr('The saved token') : tr('The saved password')} {tr('is deleted: it must be entered again to reconnect.')}</p>{/if}
    <div class="row"><button class="main" onclick={() => cut(now)}>{tr('Disconnect')}</button><button onclick={() => (cutting = false)}>{tr('Cancel')}</button></div>
  </Modal>
{/if}

<style>
  .page { width: 100%; max-width: 980px; display: grid; grid-template-columns: minmax(200px, 280px) minmax(0, 1fr); gap: 18px; align-items: start; }
  .list { display: grid; gap: 8px; }
  .list button { height: auto; padding: 12px 14px; display: flex; align-items: center; gap: 14px; text-align: left; background: var(--s1); }
  .list button:hover { background: var(--s2); }
  .list [aria-pressed='true'] { outline: 2px solid var(--gold); }
  .list i { width: 22px; text-align: center; font-size: 18px; color: var(--blue); }
  .list button > span { display: grid; gap: 2px; }
  .list p { font-size: 13px; margin-top: 4px; }
  b { font-weight: 600; }
  small, .state { color: var(--dim); display: flex; align-items: center; gap: 7px; font-size: 13px; }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; background: var(--s3); }
  .dot.good { background: #6fcf97; }
  .dot.warn { background: var(--gold); }
  article { background: var(--s1); border-radius: var(--r); padding: 18px; display: grid; gap: 12px; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  header h2 { font-size: 18px; }
  h3 { font-size: 13px; font-weight: 500; color: var(--dim); margin-top: 4px; }
  ol { margin: 0; padding-left: 20px; display: grid; gap: 6px; line-height: 1.5; }
  code { display: block; user-select: text; overflow-wrap: anywhere; font-family: Consolas, monospace; background: var(--bg); padding: 6px 10px; border-radius: 6px; margin-top: 4px; }
  .out { justify-self: start; }
  .uses { display: grid; gap: 4px; }
  .uses button { display: flex; align-items: center; gap: 12px; text-align: left; }
  .uses button span { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .uses i { font-size: 11px; color: var(--dim); }
  .end { margin-top: 4px; }
  .why { color: var(--gold); }
  .fine { color: #6fcf97; }
  ul { margin: 0; padding-left: 20px; line-height: 1.6; overflow-y: auto; }
</style>
