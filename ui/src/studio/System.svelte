<script lang="ts">
  import { locale, tr } from '../tr'
  import { toast } from '../link.svelte'
  import { openMenu } from './context.svelte'
  import Modal from './Modal.svelte'
  import { api, attempt, load } from './store.svelte'

  interface Update { version: string | null; checked: boolean; installing: boolean; error: string | null; when: number | null; news: { version: string; text: string }[] }
  interface Sys {
    version: string; folder: string; lan: boolean; faders: boolean; autostart: boolean
    phone: string | null; phones: Phone[]; installed: boolean; auto: boolean; rests: boolean; share: boolean; tint: boolean; language: string | null; update: Update
  }
  interface Phone { id: string; name: string; since: number; here: string | null }
  interface Copy { name: string; time: number; changes: string[] | null }

  const tabs = [['general', tr('General')], ['phone', tr('Phone')], ['updates', tr('Updates')], ['backups', tr('Backups')]] as const
  let tab = $state<(typeof tabs)[number][0]>('general')
  let s = $state<Sys | null>(null)
  let copies = $state<Copy[]>([])
  let picked = $state('')
  let asking = $state<'phones' | 'copy' | null>(null)
  let busy = $state(false)
  let leaving = $state<Phone | null>(null)
  const copy = $derived(copies.find((c) => c.name === picked) ?? copies[0])

  const read = () => api<Sys>('system').then((n) => (s = n), () => {})
  const list = () => api<Copy[]>('backups').then((n) => (copies = n), () => {})
  read()
  $effect(() => {
    if (tab === 'backups') list()
  })
  $effect(() => {
    // Phones and updates change by themselves; the switches don't.
    const timer = setInterval(async () => {
      const now = await api<Sys>('system').catch(() => null)
      if (now && s && !busy) Object.assign(s, { phones: now.phones, phone: now.phone, update: now.update })
    }, 3000)
    return () => clearInterval(timer)
  })

  const restarting = () => toast(s?.installed ? tr('Nexus is restarting…') : tr('It takes effect at the next start'))
  async function change() {
    const { lan, faders, autostart, auto, rests, share, tint, language } = s!
    const answer = await attempt(api<{ restart: boolean }>('system', 'PUT', { lan, faders, autostart, auto, rests, share, tint, language }))
    if (answer?.restart) restarting()
    if (!answer) read()
  }
  async function restart() {
    if (await attempt(api('system/restart', 'POST'))) restarting()
  }
  async function update(ask: 'check' | 'install') {
    busy = true
    const now = await attempt(api<Update>('update', 'POST', { ask }))
    if (now) s!.update = now
    busy = false
  }
  /** Without `phone`: all of them. */
  async function forget(phone?: Phone) {
    asking = leaving = null
    const answer = await attempt(api<{ phones: Phone[] }>('phone/forget', 'POST', { id: phone?.id }))
    if (answer) s!.phones = answer.phones
  }
  async function copyAddress(text: string) {
    const done = await navigator.clipboard.writeText(text).then(() => true, () => false)
    toast(done ? tr('Address copied') : tr('Can’t copy: the address is written above'))
  }

  async function keep() {
    const answer = await attempt(api<{ new: boolean }>('backups', 'PUT'))
    if (!answer) return
    await list()
    picked = copies[0]?.name ?? ''
    toast(answer.new ? tr('Backup created') : tr('The last backup is already the same as now'))
  }
  async function restore(c: Copy) {
    if (!(await attempt(api('backups', 'POST', { name: c.name })))) return
    await load()
    await list()
    toast(tr('Backup restored. The previous one is still in the list.'))
  }
  async function drop() {
    asking = null
    if (await attempt(api('backups', 'DELETE', { name: copy.name }))) await list()
  }
  async function exportFile(c?: Copy) {
    const answer = await attempt(api<{ done: boolean }>('export', 'POST', c && { name: c.name }))
    if (answer?.done) toast(c ? tr('Backup exported') : tr('Configuration exported'))
  }
  async function importFile() {
    if (!(await attempt(api<{ done: boolean }>('import', 'POST')))?.done) return
    await load()
    await list()
    toast(tr('Configuration imported'))
  }
  function context(e: MouseEvent, c: Copy) {
    picked = c.name
    openMenu(e, [
      { icon: 'fa-solid fa-clock-rotate-left', name: tr('Restore'), run: () => restore(c) },
      { icon: 'fa-solid fa-file-export', name: tr('Export…'), run: () => exportFile(c) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete…'), bad: true, run: () => (asking = 'copy') },
    ])
  }

  function when(t: number) {
    const d = new Date(t * 1000)
    const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 86_400_000)
    const day = days === 0 ? tr('Today') : days === 1 ? tr('Yesterday') : d.toLocaleDateString(locale, { weekday: 'short', day: 'numeric', month: 'short' })
    return `${day}, ${d.toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })}`
  }
</script>

<section>
  <h1>{tr('System')}</h1>
  <div class="tabs">
    {#each tabs as [id, name] (id)}<button aria-pressed={tab === id} onclick={() => (tab = id)}>{name}</button>{/each}
  </div>
  {#if !s}<p role="status">{tr('Reading the settings…')}</p>
  {:else if tab === 'general'}
    <article>
      {#if s.installed}
        <label><span><b>{tr('Start with Windows')}</b><small>{tr('Nexus starts by itself when you turn on the PC')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.autostart} onchange={change} /></label>
      {/if}
      <label><span><b>{tr('Pico faders')}</b><small>{tr('Nexus restarts when you change it')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.faders} onchange={change} /></label>
      <label>
        <span><b>{tr('Language')}</b><small>{tr('Page names and texts you wrote stay as they are. Nexus restarts when you change it')}</small></span>
        <select bind:value={s.language} onchange={change}>
          <option value={null}>{tr('Like Windows')}</option><option value="en">English</option><option value="it">Italiano</option>
        </select>
      </label>
    </article>
    <article>
      {#if s.installed}<div><span><b>{tr('Restart Nexus')}</b><small>{tr('If something stops responding')}</small></span><button onclick={restart}>{tr('Restart')}</button></div>{/if}
      <div><span><b>{tr('Nexus files')}</b><small class="path">{s.folder}</small></span><button onclick={() => attempt(api('system/folder', 'POST'))}>{tr('Open the folder')}</button></div>
    </article>
    <p>Nexus {s.version}</p>
  {:else if tab === 'phone'}
    <article>
      <label><span><b>{tr('Use Nexus from the phone')}</b><small>{tr('Only on the home network. Nexus restarts when you change it')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.lan} onchange={change} /></label>
      <label><span><b>{tr('Go dark with the PC')}</b><small>{tr('When Windows turns the screens off the phone goes dark too. A touch turns everything on again')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.rests} onchange={change} /></label>
      <label><span><b>{tr('Colors of the music')}</b><small>{tr('While something plays, the deck takes the colors of its cover')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.tint} onchange={change} /></label>
      <label><span><b>{tr('Share between phone and PC')}</b><small>{tr('On the phone, Share and then Nexus: photos and files go to Downloads, links open, texts are copied. From the PC, right click on a file, Send to')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.share} onchange={change} /></label>
    </article>
    {#if s.phone}
      {@render pairing(s.phone)}
      {#if s.phones.length}
        <h2>{tr('Approved phones')}</h2>
        <article>
          {#each s.phones as p (p.id)}
            <div><span><b>{p.name}</b><small>{p.here ? tr('Connected now from {0}', p.here) : tr('Not connected')}{tr('. Approved:')} {when(p.since)}</small></span><button onclick={() => (leaving = p)}>{tr('Forget…')}</button></div>
          {/each}
          {#if s.phones.length > 1}<div><span></span><button onclick={() => (asking = 'phones')}>{tr('Forget all…')}</button></div>{/if}
        </article>
      {/if}
    {:else if s.lan}<p>{tr('Can’t find this PC’s address: check that it’s connected to the home network.')}</p>{/if}
  {:else if tab === 'updates'}
    <article>
      <div>
        <span role="status">
          <b>Nexus {s.version}</b>
          <small>
            {#if !s.installed}{tr('This is a test copy: it doesn’t update.')}
            {:else if s.update.installing}{tr('Installing version')} {s.update.version}{tr(': Nexus closes and opens again by itself.')}
            {:else if s.update.error}{s.update.error}
            {:else if s.update.version}{tr('Ready to install: version')} {s.update.version}.
            {:else if s.update.checked}{tr('The latest version.')}{/if}
            {#if s.update.when}{tr('Checked:')} {when(s.update.when)}{/if}
          </small>
        </span>
        {#if s.installed}
          {#if s.update.version}<button class="main" disabled={busy || s.update.installing} onclick={() => update('install')}>{tr('Update now')}</button>{/if}
          <button disabled={busy || s.update.installing} onclick={() => update('check')}>{busy ? tr('One moment…') : tr('Check')}</button>
        {/if}
      </div>
      {#if s.installed}
        <label><span><b>{tr('Update automatically')}</b><small>{tr('When the PC has been idle for ten minutes and no game is running')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.auto} onchange={change} /></label>
      {/if}
    </article>
    {#if s.update.news.length}
      <h2>{tr('What’s new')}</h2>
      <article>
        {#each s.update.news as n (n.version)}
          <div><span><b>{n.version}{n.version === s.version ? tr(', the one you have') : ''}</b><small class="text">{n.text || tr('No notes.')}</small></span></div>
        {/each}
      </article>
    {/if}
  {:else}
    <div class="row">
      <button onclick={keep}>{tr('Back up now')}</button><button onclick={() => exportFile()}>{tr('Export…')}</button><button onclick={importFile}>{tr('Import…')}</button>
    </div>
    <p>{tr('While you edit, Nexus keeps one every ten minutes at most, up to 30. Then it removes the oldest.')}</p>
    {#if copy}
      <div class="page">
        <div class="list">
          {#each copies as c (c.name)}
            <button aria-pressed={c === copy} onclick={() => (picked = c.name)} oncontextmenu={(e) => context(e, c)}>{when(c.time)}</button>
          {/each}
        </div>
        <article class="detail">
          <h2>{when(copy.time)}</h2>
          {#if copy.changes === null}<p>{tr('It’s the oldest: there is no earlier backup to compare it with.')}</p>
          {:else if copy.changes.length}
            <p>{tr('Compared with the previous backup:')}</p>
            <ul>{#each copy.changes as c (c)}<li>{c}</li>{/each}</ul>
          {:else}<p>{tr('Same as the previous backup.')}</p>{/if}
          <div class="row">
            <button class="main" onclick={() => restore(copy)}>{tr('Restore')}</button>
            <button onclick={() => exportFile(copy)}>{tr('Export…')}</button>
            <button class="quiet" onclick={() => (asking = 'copy')}>{tr('Delete…')}</button>
          </div>
        </article>
      </div>
    {:else}<p>{tr('No backups yet.')}</p>{/if}
  {/if}
</section>

{#snippet pairing(address: string)}
  <article>
    <div class="top">
      <img src="/api/phone/qr.svg" alt={tr('QR code with the address of Nexus')} width="132" height="132" />
      <span>
        <b>{tr('Connect a phone')}</b>
        <small>{tr('Scan the code with the phone’s camera, or open')} <code>{address}</code></small>
        <small>{tr('The phone offers to install the Nexus app, straight from this PC. No cable needed.')}</small>
        <small>{tr('Then it shows a number: approve the same one here.')}</small>
        <span><button onclick={() => copyAddress(address)}>{tr('Copy address')}</button></span>
      </span>
    </div>
  </article>
{/snippet}

{#if leaving}
  {@render bye(tr('Forget {0}?', leaving.name), tr('It’s disconnected at once. To use it again it must be approved again with the number.'), () => forget(leaving!))}
{:else if asking === 'phones'}
  {@render bye(tr('Forget all the phones?'), tr('They’re disconnected at once. Each one, including the one in use now, must be approved again with the number.'), () => forget())}
{:else if asking === 'copy' && copy}
  <Modal small title={tr('Delete the backup?')} onclose={() => (asking = null)}>
    <p>{when(copy.time)}{tr('. It can’t be recovered. The current pages stay as they are.')}</p>
    <div class="row"><button class="main" onclick={drop}>{tr('Delete')}</button><button onclick={() => (asking = null)}>{tr('Cancel')}</button></div>
  </Modal>
{/if}

{#snippet bye(title: string, text: string, go: () => void)}
  <Modal small {title} onclose={() => (asking = leaving = null)}>
    <p>{text}</p>
    <div class="row"><button class="main" onclick={go}>{tr('Forget')}</button><button onclick={() => (asking = leaving = null)}>{tr('Cancel')}</button></div>
  </Modal>
{/snippet}

<style>
  .tabs { display: flex; gap: 6px; }
  .tabs button { background: none; color: var(--dim); font-weight: 500; }
  .tabs [aria-pressed='true'] { background: var(--s2); color: var(--gold); }
  article { background: var(--s1); border-radius: var(--r); }
  article > label, article > div:not(.row) { display: flex; align-items: center; gap: 14px; padding: 13px 18px; }
  article > * + * { border-top: 1px solid var(--bg); }
  label { cursor: pointer; }
  article span { flex: 1; min-width: 0; display: grid; gap: 3px; justify-items: start; }
  article .top { align-items: flex-start; gap: 18px; }
  .top > span { gap: 8px; }
  img { border-radius: 8px; flex: none; }
  b { font-weight: 600; }
  small { color: var(--dim); font-size: 13px; line-height: 1.5; }
  .path { overflow-wrap: anywhere; user-select: text; }
  .text { white-space: pre-line; }
  code { user-select: text; color: var(--tx); font-family: Consolas, monospace; }
  .page { width: 100%; max-width: 860px; display: grid; grid-template-columns: minmax(180px, 260px) minmax(0, 1fr); gap: 18px; align-items: start; }
  .list { background: var(--s1); border-radius: var(--r); padding: 6px; display: grid; gap: 2px; max-height: 420px; overflow-y: auto; }
  .list button { background: none; text-align: left; }
  .list button:hover { background: var(--s2); }
  .list [aria-pressed='true'] { background: var(--s2); color: var(--gold); }
  .detail { padding: 18px; display: grid; gap: 12px; }
  .detail > * + * { border: 0; }
  .detail h2 { font-size: 18px; }
  ul { margin: 0; padding-left: 20px; line-height: 1.7; }
</style>
