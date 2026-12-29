<script lang="ts">
  import { locale, tr } from '../tr'
  import { nameOf, tongues } from '../tongue'
  import Icon from '../Icon.svelte'
  import { pc } from '../link.svelte'
  import Action from './Action.svelte'
  import Entity from './Entity.svelte'
  import Group from './Group.svelte'
  import { iconOf, type HomeEntity } from './home.svelte'
  import IconPicker from './IconPicker.svelte'
  import PageSettings from './PageSettings.svelte'
  import Printers from './Printers.svelte'
  import type { Program } from './ProgramPicker.svelte'
  import { api, attempt, commit, grid, remove, selected, size, studio } from './store.svelte'
  import City from './City.svelte'
  import TryIt from './TryIt.svelte'

  let { onopen }: { onopen: (i: number) => void } = $props()
  const b = $derived(selected())
  let picking = $state<string | null>(null)

  function set(key: string, value: unknown) {
    b![key] = value
    commit()
  }
  function toggle(key: string, on: boolean) {
    if (on) {
      b![key] = { type: 'exe', value: '' }
      if (key === 'altAction') b!.altId ??= crypto.randomUUID()
    } else b![key] = undefined
    commit()
  }
  /** App chosen from the list: the button takes its name, icon and state. */
  async function app(p: Program) {
    const target = b!
    target.processName = p.exe
    if (!target.name || target.name === 'App') target.name = p.name
    commit()
    if (p.game) {
      target.icon = 'fa-brands fa-steam'
      return commit()
    }
    const answer = await attempt(api<{ icon: string }>('icon', 'POST', { path: p.path }))
    if (answer) {
      target.icon = answer.icon
      commit()
    }
  }
  /** Item of the home chosen from the list: the new button takes its name and icon. */
  function thing(e: HomeEntity) {
    if (b!.name && b!.name !== tr('Home')) return
    b!.name = e.name
    b!.icon = iconOf(e.id)
    commit()
  }
  /** The name comes from the printer, unless the user wrote one. */
  function printer(address: string, name?: string) {
    b!.widgetData = address
    if (name && (!b!.name || b!.name === tr('3D printer'))) b!.name = name
    commit()
  }
  async function folder() {
    const path = (await attempt(api<{ path: string | null }>('choose/folder', 'POST')))?.path
    if (path) set('widgetData', path)
  }
  const stats: [string, string][] = [['cpu', 'CPU'], ['gpu', 'GPU'], ['ram', 'RAM'], ['cpu_temp', tr('CPU temperature')], ['gpu_temp', tr('GPU temperature')]]
  interface Sensor { id: string; device: string; name: string; kind: string; value: number }
  let sensors = $state<Sensor[] | null | undefined>()
  const units: Record<string, string> = { Temperature: '°', Fan: tr(' rpm'), Control: '%' }
  const devices = $derived([...new Set((sensors ?? []).map((s) => s.device))])
  $effect(() => {
    if (b?.elementType === 'sys_stat' && sensors === undefined) api<Sensor[] | null>('sensors').then((s) => (sensors = s), () => (sensors = null))
  })
  function sense(id: string) {
    const found = sensors?.find((s) => s.id === id)
    b!.widgetData = id
    b!.name = found?.name ?? stats.find(([k]) => k === id)?.[1] ?? b!.name
    b!.icon = found?.kind === 'Fan' || found?.kind === 'Control' ? 'fa-solid fa-fan' : id.startsWith('/') || id === 'cpu_temp' ? 'fa-solid fa-temperature-half' : 'fa-solid fa-microchip'
    commit()
  }
  const data = $derived<string>(b?.widgetData ?? '')
  const home = $derived(data.startsWith('ha:'))
  const other = $derived<any>(b?.altAction)
</script>

{#if studio.picked.length > 1}
  <Group />
{:else if !b}
  <PageSettings />
{:else}
  {#key studio.selected}
    <div class="fields">
      <div class="row">
        <button class="icon" onclick={() => (picking = 'icon')} aria-label={tr('Change icon')} style:color={b.iconColor || 'var(--blue)'}><Icon icon={b.icon || 'fa-solid fa-circle'} /></button>
        <div class="grow"><label for="name">{tr('Name')}</label><input id="name" value={b.name} oninput={(e) => set('name', e.currentTarget.value)} /></div>
      </div>

      {#if ['button', 'audio_output', 'wallpaper'].includes(b.elementType)}<TryIt target={b} />{/if}
      {#if b.elementType === 'button'}
        <Action target={b} onapp={app} onhome={thing} onscene={(s) => { if (!b.name || b.name === tr('Scene')) Object.assign(b, { name: s.name, icon: s.icon || b.icon }); commit() }} />
      {:else if b.elementType === 'category_volume'}
        <label for="what">{tr('What it adjusts')}</label>
        <select id="what" value={home ? 'ha:' : data} onchange={(e) => set('widgetData', e.currentTarget.value)}>
          {#each pc.faders?.choices.filter((c) => !c.id.startsWith('ha:')) ?? [] as c (c.id)}<option value={c.id}>{c.name}</option>{/each}
          <option value="ha:">{tr('A light or something else at home…')}</option>
        </select>
        {#if home}<Entity levels value={data.slice(3)} onpick={(e) => set('widgetData', `ha:${e.id}`)} />{/if}
      {:else if b.elementType === 'sys_stat'}
        <label for="what">{tr('What it shows')}</label>
        <select id="what" value={data} onchange={(e) => sense(e.currentTarget.value)}>
          {#each stats as [id, name] (id)}<option value={id}>{name}</option>{/each}
          {#if data.startsWith('/') && !sensors?.some((s) => s.id === data)}<option value={data}>{b.name}</option>{/if}
          {#each devices as device (device)}
            <optgroup label={device}>
              {#each sensors!.filter((s) => s.device === device) as s (s.id)}<option value={s.id}>{s.name}: {Math.round(s.value)}{units[s.kind]}</option>{/each}
            </optgroup>
          {/each}
        </select>
        {#if sensors === null}<p>{tr('The sensor service is not running: CPU temperature and fans can’t be read.')}</p>{/if}
      {:else if b.elementType === 'weather'}
        {#if pc.city || data}
          <label for="what">{tr('City')}</label>
          <input id="what" value={data} placeholder={pc.city} onchange={(e) => set('widgetData', e.currentTarget.value.trim())} />
          <p>{pc.city ? `${tr('Leave it empty for {0}, the city of the bar and of the widgets.', pc.city)} ` : ''}{tr('The city name is sent to open-meteo.com.')}</p>
        {:else}<City />{/if}
      {:else if b.elementType === 'hours'}
        <p>{tr('It has to be turned on in Games and apps, Time.')}</p>
      {:else if b.elementType === 'lyrics'}
        <p>{tr('Title and artist of what plays are sent to lrclib.net, which has the words. Nothing is sent if neither the widgets nor the bar show them.')}</p>
      {:else if b.elementType === 'printer'}
        <Printers value={data} onpick={printer} />
      {:else if b.elementType === 'timer'}
        <label for="what">{tr('Minutes')}</label>
        <input id="what" type="number" min="1" max="999" value={+data || 5} onchange={(e) => set('widgetData', e.currentTarget.value)} />
      {:else if b.elementType === 'dice'}
        <label for="what">{tr('Sides')}</label>
        <input id="what" type="number" min="2" max="100" value={+data || 6} onchange={(e) => set('widgetData', e.currentTarget.value)} />
      {:else if b.elementType === 'wallpaper'}
        <label for="what">{tr('Picture folder')}</label>
        <div class="row"><input id="what" class="grow" value={data} onchange={(e) => set('widgetData', e.currentTarget.value.trim())} /><button onclick={folder}>{tr('Browse…')}</button></div>
        <p>{tr('A tap moves to the next wallpaper. Hold to choose.')}</p>
      {:else if b.elementType === 'ask' || b.elementType === 'dictate'}
        <label for="what">{tr('Language you speak')}</label>
        <select id="what" value={data} onchange={(e) => set('widgetData', e.currentTarget.value)}>
          <option value="">{tr('The one of the phone')}</option>
          {#each tongues as tag (tag)}<option value={tag}>{nameOf(tag, locale)}</option>{/each}
        </select>
        {#if b.elementType === 'dictate'}
          <label for="from">{tr('Microphone')}</label>
          <select id="from" value={b.dictateFrom ?? ''} onchange={(e) => set('dictateFrom', e.currentTarget.value || undefined)}>
            <option value="">{tr('Of the PC')}</option>
            <option value="phone">{tr('Of the phone')}</option>
          </select>
          <p>{tr('Hold it and speak: the PC writes what you say where the cursor is.')}</p>
          {#if b.dictateFrom === 'phone'}<p>{tr('Your voice becomes text with the speech service of the phone, usually Google’s. It needs the Nexus app on the phone.')}</p>
          {:else}<p>{tr('It uses the voice typing of Windows, the one of Win+H, without showing its window: same microphone and same settings. The language needs its keyboard in Windows.')}</p>{/if}
        {:else}
        <p>{tr('A tap and the phone listens to your question: the answer arrives there. Who answers is chosen in Connections, AI.')}</p>
        <p>{tr('Your voice becomes text with the speech service of the phone, usually Google’s. The question goes to who answers.')}</p>
        {/if}
      {:else if b.elementType === 'touchpad'}
        <p>{tr('A tap and the phone becomes the touchpad and the keyboard of the PC. Without this key on the pages, no phone can move the mouse or press keys.')}</p>
      {:else if b.elementType === 'media'}
        <p>{tr('Hold to choose what to listen to on Spotify.')}</p>
      {:else if b.elementType === 'battery'}
        <fieldset>
          <legend>{tr('Devices')}</legend>
          {#each pc.batteries as d (d.id)}
            <label class="check"><input type="checkbox" checked={!(b.hiddenDevices ?? []).includes(d.id)} onchange={(e) => set('hiddenDevices', [...(b.hiddenDevices ?? []).filter((x: string) => x !== d.id), ...(e.currentTarget.checked ? [] : [d.id])])} /> {d.name}</label>
          {:else}<p>{tr('No device is on.')}</p>{/each}
        </fieldset>
      {:else if b.elementType === 'folder' && b.folder}
        <button class="full" onclick={() => onopen(studio.selected!)}>{tr('Open the folder')}</button>
        <div class="two">
          <div><label for="fr">{tr('Rows')}</label><input id="fr" type="number" min="1" max="10" value={b.folder.rows} onchange={(e) => { size(b.folder, 'rows', +e.currentTarget.value, 10); e.currentTarget.value = `${b.folder.rows}` }} /></div>
          <div><label for="fc">{tr('Columns')}</label><input id="fc" type="number" min="1" max="10" value={b.folder.cols} onchange={(e) => { size(b.folder, 'cols', +e.currentTarget.value, 10); e.currentTarget.value = `${b.folder.cols}` }} /></div>
        </div>
      {/if}

      {#if ['button', 'folder', 'audio_output', 'audio_input', 'ask', 'dictate', 'touchpad'].includes(b.elementType)}
        <label class="check"><input type="checkbox" checked={b.showLabel ?? true} onchange={(e) => set('showLabel', e.currentTarget.checked)} /> {tr('Show the label')}</label>
        {#if b.actionType === 'home_assistant' && !b.actionValue?.startsWith('camera.')}
          <label for="state">{tr('State (open, off, 50%…)')}</label>
          <select id="state" value={b.homeState === 'none' ? 'hidden' : (b.homeState ?? '')} onchange={(e) => set('homeState', e.currentTarget.value || undefined)}>
            <option value="">{tr('Text and dot')}</option>
            <option value="quiet">{tr('Only the dot when active')}</option>
            <option value="hidden">{tr('Hidden')}</option>
          </select>
        {/if}
        <label for="size">{tr('Icon size')}</label>
        <input id="size" type="range" min="0.5" max="2.5" step="0.1" value={b.iconScale ?? 1} oninput={(e) => set('iconScale', +e.currentTarget.value)} />
        <div class="row">
          <label class="grow" for="color">{tr('Icon color#one')}</label>
          <input id="color" type="color" value={b.iconColor || '#6fb4f8'} oninput={(e) => set('iconColor', e.currentTarget.value)} />
          {#if b.iconColor}<button class="quiet" onclick={() => set('iconColor', undefined)}>{tr('Remove')}</button>{/if}
        </div>
      {/if}

      {#if b.fromHome !== undefined}
        <label class="check"><input type="checkbox" checked={!!b.fromHome} onchange={(e) => set('fromHome', e.currentTarget.checked ? undefined : false)} /> {tr('Follow Home Assistant')}</label>
        <p>{tr('Name, icon and action changes in the dashboard show up here too. What you edit here stays as it is.')}</p>
      {/if}

      {#if b.elementType === 'button'}
        <details open={!!(b.onIcon || b.onName)}>
          <summary>{tr('When it’s active')}</summary>
          <p>{tr('For running apps, mute, lights that are on and OBS.')}</p>
          <div class="row">
            <button class="icon" onclick={() => (picking = 'onIcon')} aria-label={tr('Icon when active')}><Icon icon={b.onIcon || b.icon} /></button>
            <div class="grow"><label for="onname">{tr('Name')}</label><input id="onname" value={b.onName ?? ''} placeholder={b.name} oninput={(e) => set('onName', e.currentTarget.value || undefined)} /></div>
          </div>
          {#if b.onIcon}<button class="quiet" onclick={() => set('onIcon', undefined)}>{tr('Use the same icon')}</button>{/if}
          <label for="exe">{tr('Program to follow')}</label>
          <input id="exe" value={b.processName ?? ''} placeholder="spotify.exe" onchange={(e) => set('processName', e.currentTarget.value.trim())} />
        </details>
        <details open={!!b.holdAction}>
          <summary>{tr('Hold')}</summary>
          <label class="check"><input type="checkbox" checked={!!b.holdAction} onchange={(e) => toggle('holdAction', e.currentTarget.checked)} /> {tr('Does something else')}</label>
          {#if b.holdAction}<Action target={b.holdAction} inner />{:else if b.processName}<p>{tr('Now it closes the app.')}</p>{:else if b.actionType === 'system' && b.actionValue === 'spotify_like'}<p>{tr('Now it opens the list of what to listen to.')}</p>{/if}
        </details>
        <details open={!!other}>
          <summary>{tr('Second tap')}</summary>
          <label class="check"><input type="checkbox" checked={!!other} onchange={(e) => toggle('altAction', e.currentTarget.checked)} /> {tr('Switch between two actions')}</label>
          {#if other}
            <div class="row">
              <button class="icon" onclick={() => (picking = 'altIcon')} aria-label={tr('Icon of the second action')}><Icon icon={b.altIcon || b.icon} /></button>
              <div class="grow"><label for="altname">{tr('Name')}</label><input id="altname" value={b.altName ?? ''} placeholder={b.name} oninput={(e) => set('altName', e.currentTarget.value || undefined)} /></div>
            </div>
            <Action target={other} inner />
          {/if}
        </details>
      {/if}

      <p>{b.w || 1} × {b.h || 1}{tr(', column')} {b.x + 1}{tr(', row')} {b.y + 1} {tr('of')} {grid()?.rows}</p>
      <button class="full bad" onclick={() => remove()}><i class="fa-solid fa-trash"></i> {tr('Delete')}</button>
    </div>
  {/key}
{/if}

{#if picking && b}
  <IconPicker value={b[picking] ?? ''} onclose={() => (picking = null)} onpick={(icon) => set(picking!, icon)} />
{/if}

<style>
  .icon { width: 52px; height: 52px; font-size: 24px; display: grid; place-items: center; padding: 0; }
  .bad { color: var(--bad); }
</style>
