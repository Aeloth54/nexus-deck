<!-- The answers of an AI, inside the search. -->
<script lang="ts">
  import { tr } from '../tr'
  import { act } from './host.svelte'
  import { elsewhere, type Talk } from './minds.svelte'
  import { blocks, type Piece } from './rich'

  let { talk, onback, onstop, onclose }: { talk: Talk; onback(): void; onstop(): void; onclose(): void } = $props()
  let copied = $state(false)
  let list = $state<HTMLElement>()
  /** It follows the answer, unless the user went back up to read. */
  let low = true
  $effect(() => {
    void talk.turns.at(-1)?.text
    void talk.why
    void talk.doing
    if (list && low) list.scrollTop = list.scrollHeight
  })
  const last = $derived(talk.turns.at(-1))
  function copy() {
    navigator.clipboard.writeText(last!.text).then(() => {
      copied = true
      setTimeout(() => (copied = false), 1500)
    }, () => {})
  }
  function over() {
    act({ t: 'replace', text: last!.text.trim() })
    onclose()
  }
  function leave() {
    const to = elsewhere(talk)!
    navigator.clipboard.writeText(to.copy).catch(() => {})
    act({ t: 'launch', path: to.url })
    onclose()
  }
</script>

{#snippet line(pieces: Piece[])}{#each pieces as p, i (i)}{#if p.kind === 'b'}<b>{p.text}</b>{:else if p.kind === 'code'}<code>{p.text}</code>{:else}{p.text}{/if}{/each}{/snippet}

<div class="talk" bind:this={list} onscroll={() => (low = list!.scrollHeight - list!.scrollTop - list!.clientHeight < 30)}>
  {#each talk.turns as turn, i (i)}
    {#if turn.mine}<p class="mine">{#if !i && talk.picture}<img src={talk.picture} alt="" />{/if}{turn.show ?? turn.text}</p>
    {:else}
      <div class="said">
        {#each blocks(turn.text) as b, n (n)}
          {#if b.kind === 'code'}<pre>{b.text}</pre>
          {:else if b.kind === 'ul' || b.kind === 'ol'}
            <svelte:element this={b.kind} start={b.kind === 'ol' ? b.from : undefined}>{#each b.items as item, k (k)}<li class={{ deep: item.deep }}>{@render line(item.pieces)}</li>{/each}</svelte:element>
          {:else if b.kind === 'p' || b.kind === 'h'}<p class={{ title: b.kind === 'h' }}>{@render line(b.pieces)}</p>{/if}
        {/each}
      </div>
    {/if}
  {/each}
  {#if talk.busy && (last?.mine || talk.doing)}<p class="wait" role="status">{talk.doing === 'web' ? tr('Searching the web…') : talk.doing === 'pc' ? tr('Asking Nexus…') : tr('{0} is thinking…', talk.name)}</p>{/if}
  {#if talk.why}<p class="why" role="alert">{talk.why}</p>{/if}
</div>
<!-- The keyboard stays in the box above. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="tools" onmousedown={(e) => e.preventDefault()}>
  <button onclick={onback}><i class="fa-solid fa-arrow-left"></i>{talk.about ? tr('Back') : tr('Search')}</button>
  <span></span>
  {#if talk.busy}<button onclick={onstop}><i class="fa-solid fa-stop"></i>{tr('Stop')}</button>
  {:else}
    {#if last && !last.mine}<button onclick={copy}><i class="fa-solid {copied ? 'fa-check' : 'fa-copy'}"></i>{copied ? tr('Copied') : tr('Copy')}</button>{/if}
    {#if talk.over && last && !last.mine && !talk.why}<button onclick={over} title={tr('Writes it over the selected text')}><i class="fa-solid fa-right-left"></i>{tr('Replace')}</button>{/if}
    {#if elsewhere(talk)}<button onclick={leave} title={tr('The conversation is copied too, to paste it there if it’s missing')}><i class="fa-solid fa-arrow-up-right-from-square"></i>{tr('Go on in {0}', talk.name)}</button>{/if}
  {/if}
</div>

<style>
  .talk { flex: 1; min-height: 0; overflow-y: auto; scrollbar-width: thin; padding: 14px 20px 6px; border-top: 1px solid var(--s3); display: flex; flex-direction: column; gap: 12px; user-select: text; line-height: 1.5; }
  .mine { align-self: flex-end; max-width: 85%; padding: 7px 12px; border-radius: 12px; background: var(--s3); overflow-wrap: anywhere; white-space: pre-line; }
  .mine img { display: block; max-width: 100%; max-height: 90px; margin: 3px 0 7px; border-radius: 6px; }
  .said { display: grid; gap: 9px; overflow-wrap: anywhere; }
  .said p { white-space: pre-line; }
  .title, b { font-weight: 600; }
  ul, ol { margin: 0; padding-left: 22px; display: grid; gap: 4px; }
  .deep { margin-left: 18px; }
  code, pre { font-family: 'Cascadia Mono', Consolas, monospace; font-size: 0.92em; background: var(--s2); border-radius: 5px; }
  code { padding: 1px 5px; }
  pre { margin: 0; padding: 10px 12px; overflow-x: auto; }
  .wait { color: var(--dim); }
  .why { color: var(--gold); overflow-wrap: anywhere; }
  .tools { flex: none; display: flex; gap: 4px; padding: 8px 12px; }
  .tools span { flex: 1; }
  button { height: 32px; padding: 0 11px; border-radius: 7px; color: var(--dim); display: flex; align-items: center; gap: 8px; white-space: nowrap; }
  button:hover { background: var(--s2); color: var(--tx); }
</style>
