<!-- The question to the AI, over the whole deck. The box is at the top: the keyboard covers the bottom. -->
<script lang="ts">
  import Said from './Said.svelte'
  import { locale, tr } from './tr'
  import { nameOf } from './tongue'
  import { closeVoice, enough, listen, listens, question, stop, voice } from './speech.svelte'

  let written = $state('')
  let list = $state<HTMLElement>()
  /** It follows the answer, unless the user went back up to read. */
  let low = true
  $effect(() => {
    void voice.turns.at(-1)?.text
    void voice.why
    void voice.busy
    if (list && low) list.scrollTop = list.scrollHeight
  })
  const last = $derived(voice.turns.at(-1))
  function ask(e: SubmitEvent) {
    e.preventDefault()
    low = true
    question(written)
    written = ''
    ;(document.activeElement as HTMLElement | null)?.blur()
  }
</script>

<div class="voice" role="dialog" aria-label={tr('Ask the AI')}>
  <form onsubmit={ask}>
    <button type="button" class="back" onclick={closeVoice}><i class="fa-solid fa-chevron-left"></i> {tr('Back')}</button>
    <input bind:value={written} maxlength="1000" enterkeyhint="send" autocomplete="off" placeholder={voice.turns.length ? tr('Ask something else') : tr('Write a question')} aria-label={tr('Write a question')} />
    {#if voice.busy}<button type="button" class="round" onclick={stop} aria-label={tr('Stop')}><i class="fa-solid fa-stop"></i></button>
    {:else if written.trim() || !listens}<button class="round" disabled={!written.trim()} aria-label={tr('Send')}><i class="fa-solid fa-arrow-up"></i></button>
    {:else if !voice.hearing}<button type="button" class="round" onclick={listen} aria-label={tr('Speak')}><i class="fa-solid fa-microphone"></i></button>{/if}
  </form>
  {#if voice.hearing}
    <button class="hearing" onclick={enough} aria-label={tr('Listening. Tap when you’re done')}>
      <span class="mic"><i class="fa-solid fa-microphone"></i></span>
      <span class={['heard', { dim: !voice.heard }]} aria-live="polite">{voice.heard || tr('Say your question')}</span>
      <span class="dim">{nameOf(voice.tongue, locale, true)}</span>
    </button>
  {:else}
    <div class="talk" bind:this={list} onscroll={() => (low = list!.scrollHeight - list!.scrollTop - list!.clientHeight < 30)}>
      {#each voice.turns as turn, i (i)}
        {#if turn.mine}<p class="mine">{turn.text}</p>{:else}<Said text={turn.text} />{/if}
      {/each}
      {#if voice.busy && (last?.mine || voice.doing)}<p class="dim" role="status">{voice.doing === 'web' ? tr('Searching the web…') : voice.doing === 'pc' ? tr('Asking Nexus…') : tr('Thinking…')}</p>{/if}
      {#if voice.why}<p class="why" role="alert">{voice.why}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .voice { position: fixed; inset: 0; z-index: 4; background: var(--page); display: flex; flex-direction: column; }
  form { flex: none; display: flex; align-items: center; gap: 10px; padding: 8px 14px 8px 0; }
  .back { height: 48px; padding: 0 16px 0 20px; color: var(--gold); font-weight: 600; white-space: nowrap; }
  input { flex: 1; min-width: 0; height: 48px; padding: 0 16px; border: 0; border-radius: 12px; background: var(--s1); color: var(--tx); font: inherit; font-size: 16px; }
  input::placeholder { color: var(--dim); }
  .round { flex: none; width: 48px; height: 48px; border-radius: 50%; background: var(--s3); color: var(--gold); font-size: 18px; }
  .round:disabled { color: var(--dim); }
  .hearing { flex: 1; min-height: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 24px; padding: 0 10% 24px; }
  .mic { position: relative; display: grid; place-items: center; width: 84px; height: 84px; border-radius: 50%; background: var(--s2); color: var(--gold); font-size: 32px; }
  .mic::before { content: ''; position: absolute; inset: 0; border-radius: 50%; border: 2px solid var(--gold); animation: wave 1.6s ease-out infinite; }
  @keyframes wave { from { opacity: 0.7; } to { transform: scale(1.6); opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .mic::before { animation: none; } }
  .heard { font-size: 24px; line-height: 1.35; font-weight: 500; text-align: center; overflow-wrap: anywhere; }
  .talk { flex: 1; min-height: 0; overflow-y: auto; padding: 10px 24px 24px; display: flex; flex-direction: column; gap: 14px; font-size: 18px; line-height: 1.5; }
  .talk > :global(*) { flex: none; }
  p { margin: 0; }
  .mine { align-self: flex-end; max-width: 80%; padding: 8px 14px; border-radius: 14px; background: var(--s2); overflow-wrap: anywhere; }
  .dim { color: var(--dim); }
  .why { color: var(--gold); overflow-wrap: anywhere; }
</style>
