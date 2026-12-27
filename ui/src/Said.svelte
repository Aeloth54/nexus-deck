<!-- An answer of an AI, drawn from its light Markdown. -->
<script lang="ts">
  import { blocks, type Piece } from './bar/rich'

  let { text }: { text: string } = $props()
</script>

{#snippet line(pieces: Piece[])}{#each pieces as p, i (i)}{#if p.kind === 'b'}<b>{p.text}</b>{:else if p.kind === 'code'}<code>{p.text}</code>{:else}{p.text}{/if}{/each}{/snippet}

<div class="said">
  {#each blocks(text) as b, n (n)}
    {#if b.kind === 'code'}<pre>{b.text}</pre>
    {:else if b.kind === 'ul' || b.kind === 'ol'}
      <svelte:element this={b.kind} start={b.kind === 'ol' ? b.from : undefined}>{#each b.items as item, k (k)}<li class={{ deep: item.deep }}>{@render line(item.pieces)}</li>{/each}</svelte:element>
    {:else if b.kind === 'p' || b.kind === 'h'}<p class={{ title: b.kind === 'h' }}>{@render line(b.pieces)}</p>{/if}
  {/each}
</div>

<style>
  .said { display: grid; gap: 9px; overflow-wrap: anywhere; }
  p { margin: 0; white-space: pre-line; }
  .title, b { font-weight: 600; }
  ul, ol { margin: 0; padding-left: 22px; display: grid; gap: 4px; }
  .deep { margin-left: 18px; }
  code, pre { font-family: 'Cascadia Mono', Consolas, monospace; font-size: 0.92em; background: var(--s2); border-radius: 5px; }
  code { padding: 1px 5px; }
  pre { margin: 0; padding: 10px 12px; overflow-x: auto; }
</style>
