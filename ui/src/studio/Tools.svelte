<!-- The shortcuts of the bar, all here, and the texts written with a short word. -->
<script lang="ts">
  import { tr } from '../tr'
  import { toast } from '../link.svelte'
  import { edited, read, save as keep } from './bar.svelte'
  import { api, attempt } from './store.svelte'

  interface Ready { key: string; text: string }
  let texts = $state<Ready[] | null>(null)
  api<Ready[]>('texts').then((all) => (texts = all), () => {})

  /** One still to be filled is kept here, but not saved. */
  const whole = (t: Ready) => !!t.key.trim() && !!t.text
  async function save() {
    const sent = texts!.filter(whole)
    const saved = await attempt(api<Ready[]>('texts', 'PUT', sent))
    if (!saved) return
    // Only the words change, or whoever is already in the next field would lose their place.
    if (saved.length === sent.length) sent.forEach((t, i) => (t.key = saved[i].key))
    else toast(tr('Two texts have the same short word: only the first one works'))
  }
  function add(key = '', text = '') {
    texts!.push({ key, text })
  }
  function drop(at: number) {
    texts!.splice(at, 1)
    save()
  }

  const tabs = [['keys', tr('Shortcuts')], ['texts', tr('Ready texts')]] as const
  let tab = $state<(typeof tabs)[number][0]>('keys')
  const bar = $derived(edited.bar)
  read()
  let busy = $state(false)
  async function take(color: boolean) {
    busy = true
    const done = await attempt(api<{ text: string | null }>('take', 'POST', { color }))
    if (done?.text) toast(done.text)
    busy = false
  }
</script>

{#snippet shortcut(key: 'win_key' | 'clips' | 'ask' | 'cut' | 'take' | 'color' | 'alt_tab', icon: string, name: string, about: string, keys: string[], test?: () => void)}
  <div class="line">
    <i class="fa-solid {icon}"></i>
    <span><b id="key-{key}">{name}</b>{#if about}<small>{about}</small>{/if}</span>
    {#if test}<button disabled={busy} onclick={test}>{tr('Try it')}</button>{/if}
    <span class="keys">{#each keys as k (k)}<kbd>{k}</kbd>{/each}</span>
    <input class="sw" type="checkbox" role="switch" aria-labelledby="key-{key}" disabled={!bar!.on} bind:checked={bar![key]} onchange={keep} />
  </div>
{/snippet}

<section>
  <header><h1>{tr('Tools')}</h1></header>
  <div class="tabs">
    {#each tabs as [id, name] (id)}<button aria-pressed={tab === id} onclick={() => (tab = id)}>{name}</button>{/each}
  </div>
  {#if tab === 'keys'}
    {#if !bar}<p role="status">{tr('Reading…')}</p>
    {:else}
      {#if !bar.on}<div class="row"><p>{tr('These keys work while the Nexus bar is on.')}</p><button onclick={() => (location.hash = 'bar')}>{tr('Open Bar')}</button></div>{/if}
      <h2>{tr('From the screen')}</h2>
      <article class="rows">
        {@render shortcut('take', 'fa-font', tr('Copy text from the screen'), tr('Even from pictures and videos. Windows reads it on this PC.'), ['Win', tr('Shift'), 'T'], () => take(false))}
        {@render shortcut('color', 'fa-eye-dropper', tr('Pick a color from the screen'), tr('A click copies its code, Esc closes the lens.'), ['Win', tr('Shift'), 'C'], () => take(true))}
      </article>
      <p>{tr('Turn them off if PowerToys already does it. They are also in the search of the bar and among the actions of the deck.')}</p>
      <h2>{tr('Artificial intelligence')}</h2>
      <article class="rows">
        {@render shortcut('ask', 'fa-wand-magic-sparkles', tr('Ask about the selected text'), tr('It summarizes, translates or corrects it, in any app.'), ['Win', 'Q'])}
        {@render shortcut('cut', 'fa-crop-simple', tr('Ask about a piece of the screen'), tr('You cut it and ask what it means.'), ['Win', tr('Shift'), 'Q'])}
      </article>
      <p>{tr('Who answers is chosen in Connections, AI.')}</p>
      <h2>{tr('Windows and clipboard')}</h2>
      <article class="rows">
        {@render shortcut('win_key', 'fa-table-cells-large', tr('Menu and search of Nexus'), tr('Win+S and Win+R too. Win+1…9 open the apps of the bar.'), ['Win'])}
        {@render shortcut('clips', 'fa-paste', tr('What you copied'), tr('The last 60 texts and pictures, only in memory until the PC restarts. What password managers copy is left out.'), ['Win', 'V'])}
        {@render shortcut('alt_tab', 'fa-window-restore', tr('Alt+Tab in the style of Nexus'), tr('During full screen games it stays the one of Windows.'), ['Alt', 'Tab'])}
      </article>
    {/if}
  {:else}
  <p>{tr('Write the short word in any app and the text takes its place. The search of the bar finds them too. Don’t put passwords here.')}</p>
  {#if texts}
    {#if texts.length}
      <article class="rows">
        {#each texts as t, at (at)}
          <div class="text">
            <input bind:value={t.key} onchange={save} maxlength="32" placeholder=";mail" aria-label={tr('Short word')} spellcheck="false" />
            <textarea bind:value={t.text} onchange={save} rows={Math.min(6, t.text.split('\n').length)} maxlength="20000" placeholder={tr('The whole text')} aria-label={tr('The whole text')}></textarea>
            <button class="quiet" onclick={() => drop(at)} aria-label={tr('Remove {0}', t.key)} title={tr('Remove {0}', t.key)}><i class="fa-solid fa-xmark"></i></button>
          </div>
        {/each}
      </article>
    {/if}
    <button onclick={() => add()}><i class="fa-solid fa-plus"></i> {tr('Add a text')}</button>
  {/if}
  {/if}
</section>

<style>
  .keys { display: flex; gap: 4px; justify-content: flex-end; min-width: 132px; }
  kbd { padding: 3px 8px; border: 1px solid var(--s3); border-radius: 6px; background: var(--s2); font: inherit; font-size: 12px; font-weight: 600; }
  .sw:disabled { opacity: 0.4; cursor: default; }
  .text { display: flex; align-items: flex-start; gap: 10px; padding: 12px 18px; }
  .text input { width: 130px; flex: none; }
  .text textarea { flex: 1; min-width: 0; min-height: 34px; line-height: 18px; }
</style>
