<!-- The colors of all of Nexus: this window, the bar, the deck and the widgets. -->
<script lang="ts">
  import { tr } from '../tr'
  import type { Theme } from '../theme.svelte'
  import Reading from './Reading.svelte'
  import { api, attempt } from './store.svelte'

  interface Chosen { name: string; evening: string | null; from: number; to: number; colors: Record<string, string> }
  let now = $state<{ chosen: Chosen; now: string; all: Theme[] } | null>(null)
  let why = $state('')
  const read = () => api<NonNullable<typeof now>>('theme').then((n) => ((now = n), (why = '')), (e) => (why = e.message))
  read()
  const chosen = $derived(now?.chosen)
  async function save() {
    await attempt(api('theme', 'PUT', chosen))
    await read()
  }

  const names: Record<string, [string, string]> = {
    nexus: [tr('Nexus#theme'), tr('Dark blue and gold, the one of always')],
    black: [tr('Black'), tr('True black, for OLED screens')],
    day: [tr('Day'), tr('Light, for a room full of sun')],
    glass: [tr('Glass'), tr('What is behind shows through, blurred')],
    desk: [tr('Workbench'), tr('Square corners, orange and lime')],
    wall: [tr('From the wallpaper'), tr('It takes the colors of the picture and changes with it')],
  }
  const goldOf = (id: string) => now!.all.find((t) => t.id === id)?.colors.gold ?? '#dcb86f'
  const vars = (t: Theme) => Object.entries(t.colors).map(([k, v]) => `--${k}:${v}`).join(';') + (t.pane ? `;--pane:url("${t.pane}")` : '')

  const clock = (m: number) => `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`
  function hour(which: 'from' | 'to', value: string) {
    if (!value) return
    const [h, m] = value.split(':').map(Number)
    chosen![which] = h * 60 + m
    save()
  }
  function paint(id: string, color: string | null) {
    if (color) chosen!.colors[id] = color
    else delete chosen!.colors[id]
    save()
  }
  function evening(on: boolean) {
    chosen!.evening = on ? (chosen!.name === 'black' ? 'nexus' : 'black') : null
    save()
  }
</script>

{#snippet main(id: string)}
  <label class="line">
    <i class="fa-solid fa-droplet"></i>
    <span><b>{tr('Main color')}: {names[id][0]}</b><small>{tr('For what is chosen, the main buttons and the waves. If it can’t be read, Nexus makes it lighter or darker')}</small></span>
    {#if chosen!.colors[id]}<button onclick={(e) => { e.preventDefault(); paint(id, null) }}>{tr('Its own')}</button>{/if}
    <input type="color" aria-label={tr('Main color')} value={chosen!.colors[id] ?? goldOf(id)} onchange={(e) => paint(id, e.currentTarget.value)} />
  </label>
{/snippet}

<section>
  <header><h1>{tr('Themes')}</h1></header>
  {#if !now || !chosen}<Reading text={tr('Reading the settings…')} {why} again={read} />
  {:else}
    <p>{tr('They change this window, the bar, the phone and the widgets together. The colors you chose for a button or a widget stay as they are.')}</p>
    <article class="themes">
      {#each now.all as t (t.id)}
        <button class="theme" aria-pressed={chosen.name === t.id} onclick={() => ((chosen.name = t.id), save())}>
          <span class={['shot', t.id]} style={vars(t)} aria-hidden="true">
            <span class="strip"><i class="gold"></i><u></u><u></u><b>12:30</b></span>
            <span class="tiles">
              <em><i class="fa-solid fa-music"></i></em><em><i class="fa-solid fa-lightbulb"></i></em><em class="long"><s></s></em>
              <em class="long text"><strong>Nexus</strong><small>{tr('Music')}</small></em><em class="full"><i class="fa-solid fa-check"></i></em>
            </span>
          </span>
          <b>{names[t.id][0]}</b>
          <small>{names[t.id][1]}</small>
        </button>
      {/each}
    </article>

    <article class="rows">{@render main(chosen.name)}</article>

    <h2>{tr('In the evening')}</h2>
    <article class="rows">
      <label><i class="fa-solid fa-moon"></i><span><b>{tr('Another theme in the evening')}</b><small>{tr('Nexus changes it by itself at these times')}</small></span><input class="sw" type="checkbox" role="switch" checked={!!chosen.evening} onchange={(e) => evening(e.currentTarget.checked)} /></label>
      {#if chosen.evening}
        <div class="part when">
          <select aria-label={tr('Another theme in the evening')} bind:value={chosen.evening} onchange={save}>{#each now.all as t (t.id)}<option value={t.id}>{names[t.id][0]}</option>{/each}</select>
          <label>{tr('from#time')} <input type="time" required value={clock(chosen.from)} onchange={(e) => hour('from', e.currentTarget.value)} /></label>
          <label>{tr('to#time')} <input type="time" required value={clock(chosen.to)} onchange={(e) => hour('to', e.currentTarget.value)} /></label>
          <small>{tr('Now: {0}', names[now.now][0])}</small>
        </div>
        {#if chosen.evening !== chosen.name}{@render main(chosen.evening)}{/if}
      {/if}
    </article>
  {/if}
</section>

<style>
  section > article.themes { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 12px; background: none; margin: 4px 0; }
  button.theme { height: auto; padding: 8px 8px 12px; display: grid; gap: 4px; align-content: start; text-align: left; border-radius: 12px; background: var(--s1); }
  .theme[aria-pressed='true'] { box-shadow: inset 0 0 0 2px var(--gold); }
  .theme > b { padding: 6px 6px 0; font-weight: 600; }
  .theme > small { padding: 0 6px; color: var(--dim); font-size: 13px; line-height: 1.4; }
  /* Everything inside is drawn with the colors of its theme. */
  .shot { display: grid; gap: 7px; padding: 7px; border-radius: 7px; background: var(--bg); color: var(--tx); font-size: 11px; }
  .shot.glass { background: linear-gradient(rgb(16 20 34 / 0.35) 0 0), var(--pane, none) center / cover, var(--bg); }
  .strip { display: flex; align-items: center; gap: 6px; height: 20px; padding: 0 7px; border-radius: 5px; background: var(--s1); }
  .strip i { width: 9px; height: 9px; border-radius: 50%; background: var(--gold); }
  .strip u { width: 14px; height: 9px; border-radius: 3px; background: var(--s3); }
  .strip b { margin-left: auto; font-weight: 600; }
  .tiles { display: grid; grid-template-columns: repeat(4, 1fr); gap: 5px; }
  .tiles em { height: 32px; display: grid; place-content: center; border-radius: 6px; background: var(--s1); font-style: normal; color: var(--blue); }
  .tiles .long { grid-column: span 2; }
  .tiles s { width: 78px; height: 6px; border-radius: 3px; background: linear-gradient(90deg, var(--blue) 60%, var(--s3) 0); }
  .tiles .text { grid-column: span 3; display: flex; align-items: center; justify-content: space-between; padding: 0 9px; color: var(--tx); }
  .tiles small { color: var(--dim); }
  .tiles .full { background: var(--gold); color: var(--ink); }
  .shot.desk, .shot.desk :not(.fa-solid) { border-radius: 2px; font-family: Bahnschrift, 'Segoe UI', sans-serif; }
  .when { display: flex; align-items: center; flex-wrap: wrap; gap: 10px 16px; padding-left: 54px; }
  .when label { display: flex; align-items: center; gap: 8px; color: var(--dim); }
  .when small { margin-left: auto; }
</style>
