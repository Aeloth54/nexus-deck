<!-- The phones that use the deck, what they share with the PC and what their screen does. -->
<script lang="ts">
  import { tr } from '../tr'
  import { toast } from '../link.svelte'
  import { openMenu } from './context.svelte'
  import Modal from './Modal.svelte'
  import Reading from './Reading.svelte'
  import { api, attempt } from './store.svelte'
  import { change, connectPhones, follow, read, system, when, type Phone } from './program.svelte'

  interface Screen { link: { state: string; why?: string }; host: string | null; password: boolean; here: string[]; app: boolean }

  follow()
  const s = $derived(system.now)
  let code = $state(false)
  let asking = $state(false)
  let leaving = $state<Phone | null>(null)

  /** Without `phone`: all of them. */
  async function forget(phone?: Phone) {
    asking = false
    leaving = null
    const answer = await attempt(api<{ phones: Phone[] }>('phone/forget', 'POST', { id: phone?.id }))
    if (answer) s!.phones = answer.phones
  }
  let naming = $state('')
  async function name(phone: Phone, to: string) {
    if (!naming) return
    naming = ''
    if (to.trim() === phone.name) return
    const answer = await attempt(api<{ phones: Phone[] }>('phone/name', 'POST', { id: phone.id, name: to }))
    if (answer) s!.phones = answer.phones
  }
  const menu = (e: MouseEvent, p: Phone) =>
    openMenu(e, [
      { icon: 'fa-solid fa-pen', name: tr('Rename'), run: () => (naming = p.id) },
      null,
      { icon: 'fa-solid fa-link-slash', name: tr('Forget…'), bad: true, run: () => (leaving = p) },
    ])
  async function copyAddress(text: string) {
    const done = await navigator.clipboard.writeText(text).then(() => true, () => false)
    toast(done ? tr('Address copied') : tr('Can’t copy: the address is written above'))
  }

  function stay() {
    asking = false
    leaving = null
  }

  // --- Its screen, turned on and off from the PC: with the Nexus app or with Fully Kiosk
  let screen = $state<Screen | null>(null)
  const look = () => api<{ phone: Screen }>('links').then((n) => (screen = n.phone), () => {})
  $effect(() => {
    look().then(() => {
      // About Fully something is known only by asking.
      if (screen?.password && screen.link.state === 'off') api('links/test', 'POST', { service: 'phone' }).then(look, look)
    })
    const timer = setInterval(look, 2000)
    return () => clearInterval(timer)
  })
  const reached = $derived(!!screen && (screen.app || screen.password))
  let busy = $state(false)
  let host = $state<string | null>(null)
  let password = $state('')
  type Said = { good: boolean; text: string } | null
  /** Of the two buttons, and of Fully Kiosk. */
  let turned = $state<Said>(null)
  let result = $state<Said>(null)
  async function work(done: string, job: () => Promise<unknown>) {
    busy = true
    const said = await job().then(() => ({ good: true, text: done }), (e) => ({ good: false, text: e.message as string }))
    busy = false
    await look()
    return said
  }
  const turn = async (on: boolean) => (turned = await work(on ? tr('Screen turned on.') : tr('Screen turned off.'), () => api('phone/screen', 'POST', { on })))
  async function fully(e: SubmitEvent) {
    e.preventDefault()
    if (!password && !screen!.password) return void (result = { good: false, text: tr('Missing: {0}', tr('Remote Admin password')) })
    const values = Object.entries({ phone_host: (host ?? screen!.host ?? '').trim(), phone_password: password.trim() }).filter(([, v]) => v)
    result = await work(tr('The phone is responding.'), async () => {
      await api('links', 'PUT', Object.fromEntries(values))
      await api('links/test', 'POST', { service: 'phone' })
    })
    if (result.good) [host, password] = [null, '']
  }
  const unlink = async () => (result = await work(tr('{0} is disconnected.', 'Fully Kiosk'), () => api('links', 'PUT', { phone_password: '' })))
</script>

<section>
  <header>
    <h1>{tr('Phone')}</h1>
    {#if s}<label title={tr('Only on the home network. Nexus restarts when you change it')}>{s.lan ? tr('On') : tr('Off')}<input class="sw" type="checkbox" role="switch" aria-label={tr('Use Nexus from the phone')} bind:checked={s.lan} onchange={change} /></label>{/if}
  </header>
  {#if !s}<Reading text={tr('Reading the settings…')} why={system.why} again={read} />
  {:else if !s.lan}
    <p>{tr('Turn it on to use an old phone as a deck: buttons, volumes and widgets of the PC. Only on the home network. Nexus restarts when you change it')}</p>
    <button class="main" onclick={connectPhones}><i class="fa-solid fa-mobile-screen"></i> {tr('Connect a phone')}</button>
  {:else}
    <h2>{tr('Your phones')}</h2>
    <article class="rows">
      {#each s.phones as p (p.id)}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="line" oncontextmenu={(e) => menu(e, p)}>
          <i class="fa-solid fa-mobile-screen"></i>
          <span>{#if naming === p.id}<input value={p.name} maxlength="40" aria-label={tr('Name of the phone')} spellcheck="false" {@attach (e) => (e as HTMLInputElement).select()} onblur={(e) => name(p, e.currentTarget.value)} onkeydown={(e) => { if (e.key === 'Enter') e.currentTarget.blur(); else if (e.key === 'Escape') naming = '' }} />{:else}<b>{p.name}</b>{/if}<small><em class={{ here: p.here }}></em>{p.here ? tr('Connected now from {0}', p.here) : tr('Not connected')}{tr('. Approved:')} {when(p.since)}</small></span>
          <button class="quiet" onclick={() => (naming = p.id)} aria-label={tr('Rename')} title={tr('Rename')}><i class="fa-solid fa-pen"></i></button>
          <button onclick={() => (leaving = p)}>{tr('Forget…')}</button>
        </div>
      {/each}
      {#if !s.phone}<div class="line"><span><small>{tr('Can’t find this PC’s address: check that it’s connected to the home network.')}</small></span></div>
      {:else}
        <div class="line">
          <i class="fa-solid fa-qrcode"></i>
          <span><b>{s.phones.length ? tr('Connect another phone') : tr('Connect a phone')}</b><small>{tr('Nexus shows a code to scan. No cable needed.')}</small></span>
          {#if s.phones.length > 1}<button class="quiet" onclick={() => (asking = true)}>{tr('Forget all…')}</button>{/if}
          {#if s.phones.length}<button aria-expanded={code} onclick={() => (code = !code)}>{code ? tr('Hide the code') : tr('Show the code')}</button>{/if}
        </div>
        {#if code || !s.phones.length}
          <div class="part code">
            <img src="/api/phone/qr.svg" alt={tr('QR code with the address of Nexus')} width="132" height="132" />
            <ol>
              <li>{tr('Scan the code with the phone’s camera, or open')} <code>{s.phone}</code></li>
              <li>{tr('The phone offers to install the Nexus app, straight from this PC. No cable needed.')}</li>
              <li>{tr('Then it shows a number: approve the same one here.')}</li>
              <li class="bare"><button onclick={() => copyAddress(s!.phone!)}>{tr('Copy address')}</button></li>
            </ol>
          </div>
        {/if}
      {/if}
    </article>

    <h2>{tr('Between phone and PC')}</h2>
    <article class="rows">
      <label><i class="fa-solid fa-share-nodes"></i><span><b>{tr('Share between phone and PC')}</b><small>{tr('On the phone, Share and then Nexus: photos and files go to Downloads, links open, texts are copied. From the PC, right click on a file, Send to')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.share} onchange={change} /></label>
      {#if s.share}
        <div class="line sub"><i class="fa-solid fa-folder-open"></i><span><b>{tr('Where the files arrive')}</b><small>{tr('In Downloads, in the Nexus folder')}</small></span><button onclick={() => attempt(api('phone/share', 'POST'))}>{tr('Open the folder')}</button></div>
      {/if}
    </article>

    <h2>{tr('Screen of the phone')}</h2>
    <article class="rows">
      <label><i class="fa-solid fa-moon"></i><span><b>{tr('Go dark with the PC')}</b><small>{tr('When Windows turns the screens off the phone goes dark too. A touch turns everything on again')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.rests} onchange={change} /></label>
      <label><i class="fa-solid fa-palette"></i><span><b>{tr('Colors of the music')}</b><small>{tr('While something plays, the deck takes the colors of its cover')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.tint} onchange={change} /></label>
      {#if reached}
        <div class="line">
          <i class="fa-solid fa-sun"></i>
          <span><b>{tr('Turn the screen on or off from here')}</b><small role="status">{turned?.text ?? (screen!.app ? tr('Nexus app connected') : screen!.link.state === 'failed' ? screen!.link.why : tr('With Fully Kiosk'))}</small></span>
          <button disabled={busy} onclick={() => turn(true)}>{tr('Turn on')}</button><button disabled={busy} onclick={() => turn(false)}>{tr('Turn off')}</button>
        </div>
      {/if}
    </article>
    {#if screen?.app}<p>{tr('When the PC is off the screen goes black: a tap turns it on, and so does the PC when it’s back. Change this on the phone: swipe from the top edge and open Settings.')}</p>{/if}

    {#if screen}
      <details>
        <summary>{tr('I use Fully Kiosk instead of the Nexus app')}</summary>
        <article>
          <p>{tr('In Fully open the settings, then Remote Administration. Turn it on, choose a password and enter it here: Nexus uses it only to turn the screen on and off.')}</p>
          <form class="fields" onsubmit={fully}>
            <label for="fhost">{tr('Address')}</label>
            <input id="fhost" autocomplete="off" spellcheck="false" value={host ?? screen.host ?? ''} placeholder={tr('filled in by the first phone that opens the deck')} oninput={(e) => (host = e.currentTarget.value)} />
            {#if screen.here.length}<p>{tr('The deck is open now on:')} {#each screen.here as ip (ip)}<button type="button" class="quiet" onclick={() => (host = ip)}>{ip}</button>{/each}</p>{/if}
            <label for="fpass">{tr('Remote Admin password')}</label>
            <input id="fpass" type="password" autocomplete="off" bind:value={password} placeholder={screen.password ? tr('Saved, type here to change it') : ''} />
            <div class="row">
              <button class="main" type="submit" disabled={busy}>{busy ? tr('One moment…') : tr('Connect')}</button>
              {#if screen.password}<button type="button" class="quiet" disabled={busy} onclick={unlink}>{tr('Disconnect')}</button>{/if}
              {#if result}<span class={result.good ? 'fine' : 'why'} role="status">{result.text}</span>{/if}
            </div>
          </form>
        </article>
      </details>
    {/if}
  {/if}
</section>

{#if leaving}
  {@render bye(tr('Forget {0}?', leaving.name), tr('It’s disconnected at once. To use it again it must be approved again with the number.'), () => forget(leaving!))}
{:else if asking}
  {@render bye(tr('Forget all the phones?'), tr('They’re disconnected at once. Each one, including the one in use now, must be approved again with the number.'), () => forget())}
{/if}

{#snippet bye(title: string, text: string, go: () => void)}
  <Modal small {title} onclose={stay}>
    <p>{text}</p>
    <div class="row"><button class="danger" onclick={go}>{tr('Forget')}</button><button onclick={stay}>{tr('Cancel')}</button></div>
  </Modal>
{/snippet}

<style>
  em { display: inline-block; width: 8px; height: 8px; margin-right: 7px; border-radius: 50%; background: var(--s3); }
  em.here, .fine { color: var(--good); }
  em.here { background: currentColor; }
  .why { color: var(--gold); }
  .code { display: flex; align-items: center; gap: 24px; border-top: 0; }
  img { border-radius: 8px; flex: none; }
  ol { margin: 0; padding-left: 20px; display: grid; gap: 8px; color: var(--dim); line-height: 1.5; }
  .bare { list-style: none; }
  code { user-select: text; color: var(--tx); font-family: Consolas, monospace; }
  summary { cursor: pointer; color: var(--dim); margin-top: 6px; }
  details article { margin-top: 10px; padding: 16px 18px; display: grid; gap: 12px; background: var(--s1); border-radius: var(--r); }
  form { max-width: 420px; }
</style>
