<!-- What was copied: Enter pastes it where the keyboard was. -->
<script lang="ts">
  import { tr } from '../tr'
  import { api } from '../studio/store.svelte'
  import { act, clips, type Clip } from './host.svelte'
  import type { Item } from './Context.svelte'

  let { onclose, onmenu, age }: { onclose(): void; onmenu(e: MouseEvent, items: Item[]): void; age(when: number): string } = $props()
  let all = $state.raw<Clip[] | null>(null)
  clips().then((list) => (all = list))
  let text = $state('')
  let chosen = $state(0)
  const query = $derived(text.trim().toLowerCase())
  const found = $derived((all ?? []).filter((c) => !query || c.text?.toLowerCase().includes(query)))

  function paste(clip: Clip | undefined) {
    if (!clip) return
    act({ t: 'paste', id: clip.id })
    onclose()
  }
  function forget(clip?: Clip) {
    act({ t: 'forget', id: clip?.id ?? null })
    all = clip ? all!.filter((c) => c !== clip) : []
    chosen = Math.max(0, Math.min(chosen, found.length - 1))
  }
  function keys(e: KeyboardEvent) {
    if (e.key === 'Enter') paste(found[chosen])
    else if (e.key === 'ArrowDown') chosen = Math.min(chosen + 1, found.length - 1)
    else if (e.key === 'ArrowUp') chosen = Math.max(chosen - 1, 0)
    else if (e.key === 'Delete' && !text && found[chosen]) forget(found[chosen])
    else return
    e.preventDefault()
  }
  /** The one being saved among the ready texts, and the word for it. */
  let saving = $state<Clip | null>(null)
  let word = $state('')
  let said = $state('')
  async function save(e: SubmitEvent) {
    e.preventDefault()
    try {
      const texts = await api<{ key: string; text: string }[]>('texts')
      if (texts.some((t) => t.key === word.trim())) return void (said = tr('That word is already taken'))
      await api('texts', 'PUT', [...texts, { key: word, text: saving!.text }])
      said = tr('Saved: write {0} in any app', word.trim())
      saving = null
    } catch (e) {
      said = (e as Error).message
    }
  }
  function menu(e: MouseEvent, clip: Clip) {
    e.preventDefault()
    e.stopPropagation()
    chosen = found.indexOf(clip)
    onmenu(e, [
      { icon: 'fa-paste', name: tr('Paste'), run: () => paste(clip) },
      ...(clip.text ? [{ icon: 'fa-quote-left', name: tr('Save as a ready text'), run: () => ((saving = clip), (word = ''), (said = '')) }] : []),
      { icon: 'fa-xmark', name: tr('Forget it'), bad: true, run: () => forget(clip) },
    ])
  }
  const follow = (on: boolean) => (row: HTMLElement) => void (on && row.scrollIntoView({ block: 'nearest' }))
</script>

<header>
  <!-- svelte-ignore a11y_autofocus -->
  <input bind:value={text} oninput={() => (chosen = 0)} onkeydown={keys} autofocus spellcheck="false" placeholder={tr('Search what you copied')} aria-label={tr('Search what you copied')} {@attach (e) => (e as HTMLInputElement).focus()} />
  {#if all?.length}<button class="all" onclick={() => forget()}>{tr('Clear all')}</button>{/if}
</header>
{#if said}<p class="said" role="status">{said}</p>{/if}
<!-- The keyboard always stays in the search box. -->
<div class="list" role="presentation" onmousedown={(e) => !(e.target instanceof HTMLInputElement) && e.preventDefault()}>
  {#each found as clip, i (clip.id)}
    <div class={['row', { on: i === chosen }]} role="presentation" oncontextmenu={(e) => menu(e, clip)} {@attach follow(i === chosen)}>
      <button class="what" onclick={() => paste(clip)}>
        {#if clip.image}<img src={clip.image} alt={tr('Copied picture')} draggable="false" />{:else}<span>{clip.text}</span>{/if}
        <time>{age(clip.when)}</time>
      </button>
      {#if clip.text}<button class="x" onclick={() => ((saving = saving === clip ? null : clip), (word = ''), (said = ''))} aria-label={tr('Save as a ready text')} title={tr('Save as a ready text')}><i class="fa-solid fa-quote-left"></i></button>{/if}
      <button class="x" onclick={() => forget(clip)} aria-label={tr('Forget it')} title={tr('Forget it')}><i class="fa-solid fa-xmark"></i></button>
    </div>
    {#if saving === clip}
      <form onsubmit={save}>
        <input bind:value={word} maxlength="30" spellcheck="false" placeholder={tr('Short word, such as ;home')} aria-label={tr('Short word, such as ;home')} {@attach (e) => (e as HTMLInputElement).focus()} />
        <button disabled={!word.trim()}>{tr('Save')}</button>
      </form>
    {/if}
  {:else}
    {#if all}<p>{query ? (all.some((c) => !c.text) ? tr('Nothing found: only texts are searched, not pictures') : tr('Nothing found')) : tr('What you copy from now on appears here, until Nexus or the PC restarts.')}</p>{/if}
  {/each}
</div>

<style>
  form { display: flex; gap: 8px; padding: 4px 10px 10px; }
  form input { flex: 1; min-width: 0; height: 32px; padding: 0 10px; border-radius: 8px; background: var(--s2); border: 1px solid var(--s3); color: var(--tx); font: inherit; outline: none; }
  form button { padding: 0 14px; border-radius: 8px; background: var(--gold); color: var(--ink); font-weight: 600; }
  .said { padding: 6px 14px; color: var(--dim); }
  header { flex: none; display: flex; align-items: center; gap: 8px; padding-right: 12px; border-bottom: 1px solid var(--s3); }
  input { flex: 1; min-width: 0; height: 52px; padding: 0 18px; background: none; border: none; outline: none; color: var(--tx); font: inherit; font-size: 17px; }
  .all { padding: 6px 10px; border-radius: 7px; color: var(--blue); }
  .all:hover { background: var(--s2); }
  .list { overflow-y: auto; scrollbar-width: none; padding: 8px; }
  .row { display: flex; align-items: center; border-radius: 7px; }
  .row:hover, .on { background: var(--s2); }
  .what { flex: 1; min-width: 0; min-height: 40px; padding: 8px 10px; display: flex; align-items: center; gap: 12px; text-align: left; }
  .what span { flex: 1; min-width: 0; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; overflow-wrap: anywhere; white-space: pre-line; }
  .what img { max-width: 70%; max-height: 110px; margin-right: auto; border-radius: 5px; object-fit: contain; }
  time { flex: none; font-size: 11px; color: var(--dim); }
  .x { flex: none; width: 32px; height: 32px; margin-right: 4px; border-radius: 7px; color: var(--dim); opacity: 0; }
  .x:hover { background: var(--s3); }
  .row:hover .x, .on .x, .x:focus-visible { opacity: 1; }
  p { padding: 10px; color: var(--dim); }
</style>
