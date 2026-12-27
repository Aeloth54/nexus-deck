<!-- Small tools: text and colors taken from the screen, and texts written with a short word. -->
<script lang="ts">
  import { tr } from '../tr'
  import { toast } from '../link.svelte'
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
  let busy = $state(false)
  async function take(color: boolean) {
    busy = true
    const done = await attempt(api<{ text: string | null }>('take', 'POST', { color }))
    if (done?.text) toast(done.text)
    busy = false
  }
</script>

<section>
  <h1>{tr('Tools')}</h1>
  <h2>{tr('From the screen')}</h2>
  <article class="rows">
    <div class="tool">
      <i class="fa-solid fa-font"></i>
      <span><b>{tr('Copy text from the screen')}</b><small>{tr('Cut a piece of the screen: the text inside is copied, even from pictures and videos. Windows reads it on this PC.')}</small></span>
      <button disabled={busy} onclick={() => take(false)}>{tr('Try it')}</button>
    </div>
    <div class="tool">
      <i class="fa-solid fa-eye-dropper"></i>
      <span><b>{tr('Pick a color from the screen')}</b><small>{tr('A lens follows the mouse: a click copies the code of the color, Esc closes it.')}</small></span>
      <button disabled={busy} onclick={() => take(true)}>{tr('Try it')}</button>
    </div>
  </article>
  <p>{tr('They are also in the search of the bar, in the right click of its camera, and among the actions of the deck. Their shortcuts are turned on in Bar.')}</p>

  <h2>{tr('Ready texts')}</h2>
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
</section>

<style>
  article { background: var(--s1); border-radius: var(--r); }
  .tool { display: flex; align-items: center; gap: 18px; padding: 14px 18px; }
  .tool > i { width: 20px; text-align: center; color: var(--blue); }
  .tool span { flex: 1; min-width: 0; display: grid; gap: 3px; }
  .text { display: flex; align-items: flex-start; gap: 10px; padding: 12px 18px; }
  .text input { width: 130px; flex: none; }
  .text textarea { flex: 1; min-width: 0; min-height: 34px; line-height: 18px; }
</style>
