<!-- What is being heard, while the key to dictate is held. The touches go through. -->
<script lang="ts">
  import { dictation } from './dictate.svelte'
  import { nameOf } from './tongue'
  import { locale, tr } from './tr'

  const said = $derived(dictation.heard || dictation.written)
</script>

<div class="dictation" role="status">
  <span class={['mic', { held: dictation.held && dictation.ready }]}><i class="fa-solid fa-microphone"></i></span>
  <!-- The end is what counts. -->
  <span class={['said', { dim: !dictation.heard }]}>{said.length > 120 ? `…${said.slice(-120)}` : said || (dictation.ready ? tr('Speak: it’s written on the PC') : tr('One moment…'))}</span>
  <span class="dim">{nameOf(dictation.tongue, locale, true)}</span>
</div>

<style>
  .dictation { position: fixed; z-index: 4; top: 12px; left: 50%; transform: translateX(-50%); max-width: 84vw; display: flex; align-items: center; gap: 14px; padding: 12px 20px; border-radius: 16px; background: var(--s3); font-size: 18px; line-height: 1.35; pointer-events: none; }
  .mic { flex: none; color: var(--dim); font-size: 20px; }
  .mic.held { color: var(--gold); }
  .said { min-width: 0; overflow-wrap: anywhere; }
  .dim { color: var(--dim); }
</style>
