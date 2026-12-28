<script lang="ts">
  import { tr } from '../tr'
  import Icon from '../Icon.svelte'
  import { assign, calibrate, pc, setCount } from '../link.svelte'
  import { api, attempt } from './store.svelte'
  import { change, follow, system } from './program.svelte'
  import Volumes from './Volumes.svelte'

  follow()

  const links = {
    off: tr('For the physical faders of the desk'),
    missing: tr('Pico not found: connect it by USB'),
    busy: tr('The Pico’s port is used by another program, usually the old Nexus app'),
    connected: tr('Pico connected'),
  }
  const f = $derived(pc.faders)
  const icon = (target: string) => f?.choices.find((c) => c.id === target)?.icon ?? 'fa-solid fa-sliders'
  const tabs = [['volumi', tr('Volumes')], ['fader', tr('Faders')]] as const
  let tab = $state<(typeof tabs)[number][0]>('volumi')
</script>

<section>
  <header><h1>{tr('Audio and faders')}</h1></header>
  <div class="tabs">
    {#each tabs as [id, name] (id)}<button aria-pressed={tab === id} onclick={() => (tab = id)}>{name}</button>{/each}
  </div>
  {#if tab === 'volumi'}<Volumes />
  {:else if !f || !system.now}<p role="status">{tr('Reading the faders…')}</p>
  {:else}
    <article class="rows">
      <label><i class="fa-solid fa-sliders"></i><span><b>{tr('Pico faders')}</b><small class={['link', f.link]} role="status">{links[f.link]}. {tr('Nexus restarts when you change it')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={system.now.faders} onchange={change} /></label>
    </article>
    {#if system.now.faders}
    <h2>{tr('What each one moves')}</h2>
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
    <h2>Pico</h2>
    <article class="rows">
      <label><i class="fa-solid fa-hashtag"></i><span><b>{tr('Number of faders')}</b><small>{tr('Only the ones really connected: an empty channel sends random values.')}</small></span>
        <select value={f.faders.length} onchange={(e) => setCount(+e.currentTarget.value)}>
          {#each { length: 16 }, i (i)}<option value={i + 1}>{i + 1}</option>{/each}
        </select>
      </label>
      <div class="line"><i class="fa-solid fa-ruler-vertical"></i>
        {#if f.calibrating}
          <span><b>{tr('Move every fader all the way, up and down.')}</b></span>
          <button class="main" onclick={() => calibrate('finish')}>{tr('Save calibration')}</button>
          <button onclick={() => calibrate('cancel')}>{tr('Cancel')}</button>
        {:else}
          <span><b>{tr('Calibration')}</b><small>{tr('Needed if a fader doesn’t reach 0 or 100.')}</small></span>
          <button onclick={() => calibrate('start')} disabled={f.link !== 'connected'}>{tr('Calibrate the faders')}</button>
        {/if}
      </div>
      <div class="line"><i class="fa-solid fa-microchip"></i>
        <span role="status"><b>Firmware{f.link === 'connected' && f.firmware ? ` ${f.firmware}` : ''}</b><small>
          {#if f.flash && !f.flash.done}{tr('Uploading the firmware,')} {f.flash.percent}{tr('%. Don’t unplug the Pico.')}
          {:else}{f.flash?.error ?? (f.flash ? tr('Firmware uploaded.') : tr('Hold BOOTSEL while plugging in a new Pico. MicroPython is downloaded from the official site.'))}{/if}
        </small></span>
        {#if !f.flash || f.flash.done}
          <button disabled={f.link !== 'connected'} onclick={() => attempt(api('pico', 'POST', { new: false }))}>{f.firmware === f.bundled ? tr('Upload the firmware again') : tr('Update the firmware to {0}', f.bundled)}</button>
          <button disabled={f.link !== 'missing'} onclick={() => attempt(api('pico', 'POST', { new: true }))}>{tr('Set up a new Pico')}</button>
        {/if}
      </div>
    </article>
    {/if}
  {/if}
</section>

<style>
  .link.busy, .link.missing { color: var(--gold); }
  ol { list-style: none; padding: 0; background: var(--s1); border-radius: var(--r); }
  ol { margin: 0; }
  li { display: grid; grid-template-columns: 24px 64px minmax(120px, 220px) 1fr 34px; gap: 14px; align-items: center; padding: 10px 16px; }
  li + li { border-top: 1px solid var(--bg); }
  .icon { font-size: 18px; color: var(--blue); }
  .icon.free { color: var(--s3); }
  .bar { height: 4px; border-radius: 2px; background: var(--s3); overflow: hidden; }
  .bar i { display: block; height: 100%; background: var(--blue); transform-origin: 0 0; }
  li b { text-align: right; font-variant-numeric: tabular-nums; }
</style>
