<script lang="ts">
  import { clock } from '../clock.svelte'
  import { pc } from '../link.svelte'
  import { locale, tr } from '../tr'
  import { act, bar, joinWifi, link, look, radio, readLink, setVpn, speedTest, type Net, type Network, type Trouble, type Vpn } from './host.svelte'

  let { onclose }: { onclose: () => void } = $props()

  let net = $state.raw<Net | null>(null)
  let looking = $state(false)
  let chosen = $state('')
  let password = $state('')
  let busy = $state('')
  let wrong = $state('')

  const troubles: Record<Trouble, string> = {
    missing: tr('This PC has no Wi-Fi.'),
    denied: tr('Windows wants the location permission to show the networks.'),
    gone: tr('The network isn’t there any more.'),
    password: tr('Wrong password.'),
    failed: tr('Windows didn’t manage to connect.'),
  }
  async function search() {
    if (looking) return
    looking = true
    net = (await look().catch(() => null)) ?? net
    looking = false
  }
  search()

  /** One thing at a time, then everything is read again. */
  async function change(name: string, work: () => Promise<string>) {
    if (busy) return
    busy = name
    wrong = ''
    wrong = await work().catch(String)
    busy = ''
    if (!wrong) [chosen, password] = ['', '']
    readLink()
    await search()
  }
  const join = (n: Network) => change(n.name, async () => {
    const e = await joinWifi(n.on ? null : n.name, password || null)
    return e ? troubles[e] : ''
  })
  const vpn = (v: Vpn) => change(v.name, async () => {
    const e = await setVpn(v.name, !v.on)
    // Name and password missing or refused.
    if (e === 691 || e === 703) return tr('Windows doesn’t have the right name and password for {0}.', v.name)
    return e ? tr('{0} didn’t connect: error {1}.', v.name, e) : ''
  })
  const turn = (what: 'wifi' | 'bluetooth') => change(what, async () => {
    await radio(what)
    // Windows takes a moment to find the networks again.
    await new Promise((done) => setTimeout(done, 1200))
    return ''
  })
  const running = $derived(['ping', 'down', 'up'].includes(bar.speed.stage))
  const number = (n: number | null) => (n === null ? '–' : n.toLocaleString(locale, { maximumFractionDigits: n < 10 ? 1 : 0 }))
  const when = $derived((void clock.time, new Date(bar.speed.when).toLocaleString(locale, { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })))
  function settings(page: string) {
    act({ t: 'launch', path: `ms-settings:${page}` })
    onclose()
  }
</script>

<header>
  <h2>{link.kind === 'none' ? tr('No internet') : link.name}</h2>
  {#each [['wifi', 'Wi-Fi'], ['bluetooth', 'Bluetooth']] as const as [what, name] (what)}
    {#if pc.radios[what] !== null}<button class={['radio', { on: pc.radios[what] }]} disabled={!!busy} aria-pressed={pc.radios[what]} onclick={() => turn(what)}>{name}</button>{/if}
  {/each}
</header>

<section class="speed">
  {#each [['ping', tr('Ping'), 'ms'], ['down', tr('Download'), 'Mb/s'], ['up', tr('Upload'), 'Mb/s']] as const as [key, name, unit] (key)}
    <div class={{ now: bar.speed.stage === key }}><small>{name}</small><b>{number(bar.speed[key])}</b><small>{unit}</small></div>
  {/each}
</section>
<button class="wide" disabled={running} onclick={speedTest}>{running ? tr('Measuring…') : tr('Test the speed')}</button>
{#if bar.speed.stage === 'busy'}<p>{tr('Too many tests in a row: try again in a few minutes.')}</p>
{:else if bar.speed.stage === 'failed'}<p>{tr('The test server doesn’t answer.')}</p>
{:else if bar.speed.stage === 'done'}<p>{tr('With Cloudflare, {0}', when)}</p>{/if}

{#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}

{#if net?.vpns.length}
  <h3>{tr('VPN')}</h3>
  {#each net.vpns as v (v.name)}
    <div class="row"><i class={['fa-solid fa-shield-halved', { on: v.on }]}></i><span>{v.name}</span>
      <button class="go" disabled={!!busy} onclick={() => vpn(v)}>{busy === v.name ? '…' : v.on ? tr('Disconnect') : tr('Connect')}</button></div>
  {/each}
{/if}

{#if net?.trouble !== 'missing'}
  <h3>{tr('Wi-Fi')}<button onclick={search} disabled={looking} aria-label={tr('Look again')} title={tr('Look again')}><i class={['fa-solid fa-rotate', { 'fa-spin': looking }]}></i></button></h3>
  {#if net?.trouble}
    <p>{troubles[net.trouble]}</p>
    {#if net.trouble === 'denied'}<button class="wide" onclick={() => settings('privacy-location')}>{tr('Open the Windows settings')}</button>{/if}
  {:else if !net}<p>{tr('Looking for networks…')}</p>
  {:else}
    {#each net.networks as n (n.name)}
      <button class="row" aria-expanded={chosen === n.name} onclick={() => ((chosen = chosen === n.name ? '' : n.name), (password = ''), (wrong = ''))}>
        <i class={['fa-solid fa-wifi', { on: n.on }]} style:opacity={0.35 + n.bars * 0.16}></i><span>{n.name}</span>
        <small>{n.ghz} GHz</small>{#if n.secured}<i class="fa-solid fa-lock"></i>{/if}
      </button>
      {#if chosen === n.name}
        <form onsubmit={(e) => (e.preventDefault(), join(n))}>
          {#if n.secured && !n.on}<input type="password" bind:value={password} placeholder={tr('Password, if it’s new')} aria-label={tr('Password, if it’s new')} autocomplete="off" />{/if}
          <button class="go" disabled={!!busy}>{busy === n.name ? '…' : n.on ? tr('Disconnect') : tr('Connect')}</button>
        </form>
      {/if}
    {:else}<p>{tr('No networks around.')}</p>{/each}
  {/if}
{/if}
<button class="row" onclick={() => settings('network-status')}><i class="fa-solid fa-gear"></i><span>{tr('Open the Windows settings')}</span></button>

<style>
  header { display: flex; align-items: center; gap: 6px; margin-bottom: 12px; }
  h2 { flex: 1; min-width: 0; font-size: 14px; font-weight: 600; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  h3 { display: flex; justify-content: space-between; align-items: center; margin: 14px 0 4px; font-size: 12px; font-weight: 600; color: var(--dim); }
  h3 button { width: 28px; height: 24px; }
  button { border-radius: 7px; }
  button:disabled { opacity: 0.6; }
  .radio, .go, .wide { padding: 5px 10px; background: var(--s2); }
  :is(.radio, .go, .wide):hover:enabled { background: var(--s3); }
  .radio.on { color: var(--blue); }
  .speed { display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin-bottom: 8px; text-align: center; }
  .speed div { display: grid; padding: 8px 4px; border-radius: 8px; background: var(--s2); }
  .speed b { font-size: 18px; font-variant-numeric: tabular-nums; }
  .speed .now b { color: var(--blue); }
  small, p { color: var(--dim); }
  p { margin: 6px 0; }
  .wrong { color: var(--gold); }
  .wide { width: 100%; height: 32px; }
  .row { width: 100%; min-height: 34px; padding: 0 6px; display: flex; align-items: center; gap: 9px; text-align: left; }
  button.row:hover { background: var(--s2); }
  .row span { flex: 1; min-width: 0; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .row i { width: 16px; text-align: center; color: var(--dim); }
  .row i.on { color: var(--blue); }
  .fa-lock { font-size: 10px; }
  form { display: flex; justify-content: flex-end; gap: 6px; padding: 2px 6px 8px 31px; }
  input { flex: 1; min-width: 0; height: 30px; padding: 0 9px; border-radius: 7px; border: 1px solid var(--s3); background: var(--s2); color: inherit; }
</style>
