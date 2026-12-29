<!-- The question of an AI app: nothing changes without a yes. The program that holds it is `crates/nexus-app/src/ask.rs`. -->
<script lang="ts">
  import { tick } from 'svelte'
  import './theme.svelte'
  import { tr } from './tr'

  const tauri = (window as { __TAURI_INTERNALS__?: { invoke<T>(name: string, values?: object): Promise<T> } }).__TAURI_INTERNALS__
  let question = $state<{ title: string; lines: string[] } | null>(null)
  let card = $state<HTMLElement>()
  /** A click meant for what was there before can't answer. */
  let ready = $state(false)
  /** The window has the size of the card, or the most there is. Before that the card must not shrink. */
  let fitted = $state(false)

  $effect(() => {
    void tauri?.invoke<typeof question>('ask_state').then(async (now) => {
      question = now
      await tick()
      await document.fonts.ready
      if (card) await tauri.invoke('ask_shape', { height: card.offsetHeight + 48 })
      fitted = true
      setTimeout(() => (ready = true), 900)
    })
  })
  const answer = (yes: boolean) => ready && void tauri?.invoke('ask_answer', { yes })
</script>

{#if question}
  <div class={['card', { fitted }]} bind:this={card} role="alertdialog" aria-labelledby="what">
    <header><i class="fa-solid fa-robot"></i><h1 id="what">{question.title}</h1></header>
    {#if question.lines.length}<ul>{#each question.lines as line, i (i)}<li>{line}</li>{/each}</ul>{/if}
    <span class="left" aria-hidden="true"></span>
    <footer>
      <small>{tr('Nothing changes without your yes. With no answer it closes as a no.')}</small>
      <button disabled={!ready} onclick={() => answer(false)}>{tr('No')}</button>
      <button class="yes" disabled={!ready} onclick={() => answer(true)}>{tr('Yes, do it')}</button>
    </footer>
  </div>
{/if}

<style>
  :global(html), :global(body) { background: transparent; }
  .card {
    margin: 16px 24px 32px; display: flex; flex-direction: column; overflow: hidden; border-radius: 16px;
    background: var(--sheet); border: 1px solid var(--s3); box-shadow: 0 10px 24px rgb(0 0 0 / 0.5);
  }
  .fitted { max-height: calc(100vh - 48px); }
  header { display: flex; gap: 12px; align-items: baseline; padding: 18px 20px 14px; }
  header i { color: var(--gold); font-size: 17px; }
  h1 { font-size: 16px; font-weight: 600; line-height: 1.4; overflow-wrap: anywhere; }
  ul { margin: 0; padding: 0 20px 4px 49px; overflow-y: auto; min-height: 0; list-style: none; display: grid; gap: 7px; }
  li { color: var(--dim); line-height: 1.45; overflow-wrap: anywhere; white-space: pre-line; }
  .left { flex: none; height: 3px; margin: 10px 20px 0; border-radius: 2px; background: var(--gold); transform-origin: left; animation: left 45s linear forwards; }
  @keyframes left { to { transform: scaleX(0); } }
  footer { display: flex; align-items: center; gap: 8px; padding: 14px 20px 18px; }
  small { flex: 1; color: var(--dim); font-size: 12px; }
  button { padding: 9px 16px; border-radius: var(--r); background: var(--s2); font-weight: 500; }
  button:hover { background: var(--s3); }
  .yes, .yes:hover { background: var(--gold); color: var(--ink); }
  button:disabled { opacity: 0.45; cursor: default; }
</style>
