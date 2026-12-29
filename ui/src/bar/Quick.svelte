<!-- What one turns on and off often, all together: as with Win+A. -->
<script lang="ts">
  import { dragVolume, endDrag, keepAwake, mute, pc, wheel } from '../link.svelte'
  import { tr } from '../tr'
  import { act, link, radio, readQuick } from './host.svelte'

  let { onclose }: { onclose: () => void } = $props()

  let now = $state<{ night: boolean | null; quiet: boolean | null }>({ night: null, quiet: null })
  const read = () => void readQuick().then((n) => n && (now = n)).catch(() => {})
  read()
  let busy = $state('')
  async function turn(what: 'wifi' | 'bluetooth') {
    busy = what
    await radio(what).catch(() => {})
    setTimeout(() => (busy = ''), 1200)
  }
  function change(what: 'night' | 'quiet') {
    const on = !now[what]
    now[what] = on
    act({ t: what, on })
    // Windows may say no.
    setTimeout(read, 900)
  }
  const open = (path: string) => () => (act({ t: 'launch', path: `ms-settings:${path}` }), onclose())
  const windows = (what: 'captions' | 'cast') => () => (act({ t: 'back' }), act({ t: 'windows', what }), onclose())
  /** Name, icon, whether it's on (nothing: it only opens), what it does, and where its settings are. */
  type One = [string, string, boolean | undefined, () => void, string?]
  const all = $derived<One[]>([
    ...(pc.radios.wifi !== null ? [[tr('Wi-Fi'), 'fa-wifi', pc.radios.wifi, () => turn('wifi'), 'network-wifi'] as One] : []),
    ...(pc.radios.bluetooth !== null ? [['Bluetooth', 'fa-bluetooth-b', pc.radios.bluetooth, () => turn('bluetooth'), 'bluetooth'] as One] : []),
    ...(now.night !== null ? [[tr('Night light'), 'fa-moon', now.night, () => change('night'), 'nightlight'] as One] : []),
    ...(now.quiet !== null ? [[tr('Do not disturb'), 'fa-bell-slash', now.quiet, () => change('quiet'), 'notifications'] as One] : []),
    [tr('Stay awake'), 'fa-mug-hot', pc.power.awake !== null, () => keepAwake(pc.power.awake === null ? 0 : null)],
    [tr('Energy saver'), 'fa-leaf', undefined, open('powersleep')],
    [tr('Live captions'), 'fa-closed-captioning', undefined, windows('captions')],
    [tr('Wireless display'), 'fa-tv', undefined, windows('cast')],
    [tr('Nearby sharing'), 'fa-share-nodes', undefined, open('crossdevice')],
    [tr('Accessibility'), 'fa-universal-access', undefined, open('easeofaccess')],
    [tr('Airplane mode'), 'fa-plane', undefined, open('network-airplanemode')],
  ])
  const shows = [['internal', 'fa-desktop', tr('Only this screen')], ['clone', 'fa-clone', tr('The same on all')], ['extend', 'fa-display', tr('One after the other')], ['external', 'fa-tv', tr('Only the second')]] as const
  const master = $derived(pc.volumes.master)
  const light = $derived(pc.volumes['light:*'])
</script>

<div class="tiles">
  {#each all as [name, icon, on, run, page] (name)}
    <div class={['tile', { on }]}>
      <button onclick={run} aria-pressed={on} disabled={busy === page?.replace('network-', '')}><i class={[icon === 'fa-bluetooth-b' ? 'fa-brands' : 'fa-solid', icon]}></i><span>{name}</span></button>
      {#if page}<button class="set" onclick={open(page)} aria-label={tr('Settings of {0}', name)} title={tr('Open the Windows settings')}><i class="fa-solid fa-chevron-right"></i></button>{/if}
    </div>
  {/each}
</div>

{#if master}
  <label><button onclick={() => mute('master')} aria-label={tr('Mute {0}', tr('Volume'))} aria-pressed={master.muted}><i class="fa-solid {master.muted ? 'fa-volume-xmark' : 'fa-volume-high'}"></i></button>
    <input type="range" min="0" max="100" value={master.level ?? 0} aria-label={tr('Volume')} style:--v="{master.level ?? 0}%" oninput={(e) => dragVolume('master', e.currentTarget.valueAsNumber)} onchange={() => endDrag('master')} onwheel={(e) => wheel(e, 'master')} /><b>{master.level ?? '–'}</b></label>
{/if}
{#if light?.level != null}
  <label><i class="fa-solid fa-sun"></i>
    <input type="range" min="0" max="100" value={light.level} aria-label={tr('Brightness')} style:--v="{light.level}%" oninput={(e) => dragVolume('light:*', e.currentTarget.valueAsNumber)} onchange={() => endDrag('light:*')} onwheel={(e) => wheel(e, 'light:*')} /><b>{light.level}</b></label>
{/if}

<h3>{tr('Second screen')}</h3>
<div class="shows">
  {#each shows as [what, icon, name] (what)}<button onclick={() => (act({ t: 'project', what }), onclose())} title={name}><i class="fa-solid {icon}"></i><span>{name}</span></button>{/each}
</div>
<footer><span>{link.kind === 'none' ? tr('No internet') : link.name}</span><button onclick={open('')} aria-label={tr('Windows settings')} title={tr('Windows settings')}><i class="fa-solid fa-gear"></i></button></footer>

<style>
  .tiles { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin-bottom: 12px; }
  .tile { display: flex; height: 58px; border-radius: 10px; background: var(--s2); overflow: hidden; }
  .tile button:first-child { flex: 1; min-width: 0; padding: 8px 4px 6px 10px; display: grid; align-content: space-between; text-align: left; }
  .tile button:hover { background: var(--s3); }
  .tile i { color: var(--dim); }
  .tile span { font-size: 11.5px; line-height: 1.2; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tile .set { flex: none; width: 22px; font-size: 10px; }
  .on { background: color-mix(in srgb, var(--blue) 24%, var(--s2)); }
  .on i { color: var(--blue); }
  button:disabled { opacity: 0.5; }
  label { display: grid; grid-template-columns: 24px 1fr 28px; gap: 8px; align-items: center; height: 36px; }
  label i { color: var(--blue); text-align: center; }
  label b { text-align: right; font-weight: 500; font-variant-numeric: tabular-nums; }
  h3 { margin: 10px 0 6px; font-size: 12px; font-weight: 600; color: var(--dim); }
  .shows { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 6px; }
  .shows button { padding: 9px 4px 7px; display: grid; justify-items: center; gap: 6px; border-radius: 8px; background: var(--s2); }
  .shows button:hover { background: var(--s3); }
  .shows i { color: var(--dim); }
  .shows span { font-size: 11px; line-height: 1.2; text-align: center; color: var(--dim); }
  footer { display: flex; align-items: center; justify-content: space-between; margin: 12px -4px -6px 0; color: var(--dim); }
  footer button { width: 34px; height: 32px; border-radius: 7px; color: var(--dim); }
  footer button:hover { background: var(--s2); }
</style>
