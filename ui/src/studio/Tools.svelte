<!-- The shortcuts of the bar, all here, and the texts written with a short word. -->
<script lang="ts">
  import { tick } from 'svelte'
  import { tr } from '../tr'
  import { toast } from '../link.svelte'
  import { edited, read, save as keep } from './bar.svelte'
  import { openMenu, writable } from './context.svelte'
  import { texts } from './kept.svelte'
  import { parts } from './place.svelte'
  import Reading from './Reading.svelte'
  import { api, attempt } from './store.svelte'

  texts.read()
  const all = $derived(texts.now)
  const save = texts.save
  let query = $state('')
  /** With their place in the list: it's what is changed. */
  const shown = $derived((all ?? []).map((t, at) => ({ t, at })).filter(({ t }) => `${t.key} ${t.text}`.toLowerCase().includes(query.trim().toLowerCase())))
  async function add() {
    query = ''
    all!.push({ key: '', text: '' })
    await tick()
    document.querySelector<HTMLInputElement>('.text:last-child input')?.focus()
  }
  /** The short word is left to be chosen: two can't have the same. */
  function twin(at: number) {
    query = ''
    all!.splice(at + 1, 0, { key: '', text: all![at].text })
  }
  function drop(at: number) {
    all!.splice(at, 1)
    save()
  }
  function menu(e: MouseEvent, at: number) {
    if (writable(e.target)) return
    const { text } = all![at]
    openMenu(e, [
      { icon: 'fa-solid fa-copy', name: tr('Copy the text'), off: !text, run: () => navigator.clipboard.writeText(text).then(() => toast(tr('Copied')), () => toast(tr('Can’t copy'))) },
      { icon: 'fa-solid fa-clone', name: tr('Duplicate'), run: () => twin(at) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete'), bad: true, run: () => drop(at) },
    ])
  }

  const tabs = [['keys', tr('Shortcuts')], ['texts', tr('Ready texts')]] as const
  const tab = parts('tools', ['keys', 'texts'])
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

{#snippet shortcut(key: 'win_key' | 'clips' | 'ask' | 'cut' | 'take' | 'color' | 'alt_tab' | 'desk_tab', icon: string, name: string, about: string, keys: string[], test?: () => void)}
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
    {#each tabs as [id, name] (id)}<button aria-pressed={tab.now === id} onclick={() => (tab.now = id)}>{name}</button>{/each}
  </div>
  {#if tab.now === 'keys'}
    {#if !bar}<Reading why={edited.why} again={read} />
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
        {@render shortcut('desk_tab', 'fa-clone', tr('Win+Tab in the style of Nexus'), tr('All the desktops with their windows, to drag from one to another. The numbers of the bar open it too.'), ['Win', 'Tab'])}
      </article>
    {/if}
  {:else}
  <p>{tr('Write the short word in any app and the text takes its place. The search of the bar finds them too. Don’t put passwords here.')}</p>
  {#if all}
    {#if all.length > 10}<input class="find" type="search" bind:value={query} placeholder={tr('Search a text')} aria-label={tr('Search a text')} />{/if}
    {#if shown.length}
      <article class="rows">
        {#each shown as { t, at } (at)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="text" oncontextmenu={(e) => menu(e, at)}>
            <input bind:value={texts.now![at].key} onchange={save} maxlength="32" placeholder=";mail" aria-label={tr('Short word')} spellcheck="false" />
            <textarea bind:value={texts.now![at].text} onchange={save} rows={Math.min(6, t.text.split('\n').length)} maxlength="20000" placeholder={tr('The whole text')} aria-label={tr('The whole text')}></textarea>
            <button class="quiet" onclick={() => drop(at)} aria-label={tr('Remove {0}', t.key)} title={tr('Remove {0}', t.key)}><i class="fa-solid fa-xmark"></i></button>
          </div>
        {/each}
      </article>
    {:else}<p>{all.length ? tr('Nothing with this name.') : tr('No ready texts yet. The first could be your address, with a word such as ;home.')}</p>{/if}
    <button onclick={add}><i class="fa-solid fa-plus"></i> {tr('Add a text')}</button>
  {:else}<Reading why={texts.why} again={texts.read} />{/if}
  {/if}
</section>

<style>
  .keys { display: flex; gap: 4px; justify-content: flex-end; min-width: 132px; }
  kbd { padding: 3px 8px; border: 1px solid var(--s3); border-radius: 6px; background: var(--s2); font: inherit; font-size: 12px; font-weight: 600; }
  .find { width: min(100%, 320px); }
  .text { display: flex; align-items: flex-start; gap: 10px; padding: 12px 18px; }
  .text input { width: 130px; flex: none; }
  .text textarea { flex: 1; min-width: 0; min-height: 34px; line-height: 18px; }
</style>
