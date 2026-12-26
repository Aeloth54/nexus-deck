<!-- What is written here is saved by itself. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { attempt, api } from '../studio/store.svelte'
  import { tr } from '../tr'

  let { id, text, size, sample = false }: { id: string; text: string; size: number; sample?: boolean } = $props()
  let mine = $state(untrack(() => text))
  let writing = false
  let unsaved = false
  let timer = 0
  $effect(() => {
    const theirs = text
    // While writing, what comes from the PC is already old.
    if (!writing && !unsaved) mine = theirs
  })
  async function save() {
    clearTimeout(timer)
    if (!unsaved) return
    const now = mine
    const done = await attempt(api(`widgets/${encodeURIComponent(id)}/text`, 'PUT', { text: now }).then(() => true))
    if (done && now === mine) unsaved = false
    // Nexus may be restarting: nothing written is lost.
    else timer = window.setTimeout(save, 3000)
  }
  function changed() {
    unsaved = true
    clearTimeout(timer)
    timer = window.setTimeout(save, 600)
  }
</script>

{#if sample}<p style:font-size="{size}px">{text || tr('Write here…')}</p>
{:else}<textarea style:font-size="{size}px" bind:value={mine} oninput={changed} onfocus={() => (writing = true)} onblur={() => { writing = false; if (unsaved) save(); else mine = text }} placeholder={tr('Write here…')} aria-label={tr('Note')} spellcheck="false" maxlength="20000"></textarea>{/if}

<style>
  textarea, p { display: block; width: 100%; height: 100%; margin: 0; padding: 0; border: 0; outline: none; resize: none; background: none; color: inherit; font: inherit; letter-spacing: inherit; text-align: inherit; text-shadow: inherit; line-height: 1.5; overflow: hidden auto; scrollbar-width: thin; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  p { overflow: hidden; user-select: none; }
</style>
