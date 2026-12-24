<script lang="ts">
  import { tr } from '../tr'
  import Icon from '../Icon.svelte'
  import { assign, calibrate, pc, setCount } from '../link.svelte'
  import { api, attempt } from './store.svelte'
  import Volumes from './Volumes.svelte'

  const links = {
    off: tr('The faders are off. Turn them on in System.'),
    missing: tr('Pico not found. Connect it by USB.'),
    busy: tr('The Pico’s port is used by another program, usually the old Nexus app.'),
    connected: tr('Pico connected'),
  }
  const f = $derived(pc.faders)
  const icon = (target: string) => f?.choices.find((c) => c.id === target)?.icon ?? 'fa-solid fa-sliders'
  const tabs = [['volumi', tr('Volumes')], ['fader', tr('Faders')], ['pico', 'Pico']] as const
  let tab = $state<(typeof tabs)[number][0]>('volumi')
</script>

<section>
  <h1>{tr('Audio and faders')}</h1>
  <div class="tabs">
    {#each tabs as [id, name] (id)}<button aria-pressed={tab === id} onclick={() => (tab = id)}>{name}</button>{/each}
  </div>
  {#if tab === 'volumi'}<Volumes />
  {:else if !f}<p role="status">{tr('Reading the faders…')}</p>
  {:else if tab === 'fader'}
    {#if f.link !== 'connected'}<p class={['link', f.link]} role="status">{links[f.link]}</p>{/if}
    <ol>
      {#each f.faders as fader, i (i)}
        <li>
          <span class={['icon', { free: !fader.target }]}><Icon icon={icon(fader.target)} /></span>
          <label for="fader-{i}">{tr('Faders')} {i + 1}</label>
          <select id="fader-{i}" value={fader.target} onchange={(e) => assign(i, e.currentTarget.value)}>
            <option value="">{tr('Free')}</option>
            {#each f.choices as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
            {#if fader.target && !f.choices.some((c) => c.id === fader.target)}<option value={fader.target}>{fader.target}</option>{/if}
          </select>
          <span class="bar"><i style:transform="scaleX({(fader.v ?? 0) / 100})"></i></span>
          <b>{fader.v ?? '–'}</b>
        </li>
      {/each}
    </ol>
  {:else}
    <p class={['link', f.link]} role="status">{links[f.link]}{f.link === 'connected' && f.firmware ? `, firmware ${f.firmware}` : ''}</p>
    <div class="row">
      <label for="count">{tr('Number of faders')}</label>
      <select id="count" value={f.faders.length} onchange={(e) => setCount(+e.currentTarget.value)}>
        {#each { length: 16 }, i (i)}<option value={i + 1}>{i + 1}</option>{/each}
      </select>
      <p>{tr('Only the ones really connected: an empty channel sends random values.')}</p>
    </div>
    <div class="row">
      {#if f.calibrating}
        <strong>{tr('Move every fader all the way, up and down.')}</strong>
        <button class="main" onclick={() => calibrate('finish')}>{tr('Save calibration')}</button>
        <button onclick={() => calibrate('cancel')}>{tr('Cancel')}</button>
      {:else}
        <button onclick={() => calibrate('start')} disabled={f.link !== 'connected'}>{tr('Calibrate the faders')}</button>
        <p>{tr('Needed if a fader doesn’t reach 0 or 100.')}</p>
      {/if}
    </div>
    {#if f.link !== 'off'}
      <div class="row">
        {#if f.flash && !f.flash.done}<p role="status">{tr('Uploading the firmware,')} {f.flash.percent}{tr('%. Don’t unplug the Pico.')}</p>
        {:else}
          <button disabled={f.link !== 'connected'} onclick={() => attempt(api('pico', 'POST', { new: false }))}>{f.firmware === f.bundled ? tr('Upload the firmware again') : tr('Update the firmware to {0}', f.bundled)}</button>
          <button disabled={f.link !== 'missing'} onclick={() => attempt(api('pico', 'POST', { new: true }))}>{tr('Set up a new Pico')}</button>
          <p>{f.flash?.error ?? (f.flash ? tr('Firmware uploaded.') : tr('Hold BOOTSEL while plugging in a new Pico. MicroPython is downloaded from the official site.'))}</p>
        {/if}
      </div>
    {/if}
  {/if}
</section>

<style>
  .tabs { display: flex; gap: 6px; }
  .tabs button { background: none; color: var(--dim); font-weight: 500; }
  .tabs [aria-pressed='true'] { background: var(--s2); color: var(--gold); }
  .link.busy, .link.missing { color: var(--gold); }
  ol { list-style: none; padding: 0; background: var(--s1); border-radius: var(--r); }
  li { display: grid; grid-template-columns: 24px 64px minmax(120px, 220px) 1fr 34px; gap: 14px; align-items: center; padding: 10px 16px; }
  li + li { border-top: 1px solid var(--bg); }
  .icon { font-size: 18px; color: var(--blue); }
  .icon.free { color: var(--s3); }
  .bar { height: 4px; border-radius: 2px; background: var(--s3); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--blue); transform-origin: 0 0; }
  b { text-align: right; font-variant-numeric: tabular-nums; }
</style>
