<script lang="ts">
  import { pc } from './link.svelte'

  let { icon }: { icon: string } = $props()
</script>

{#if icon.startsWith('/user-icons/')}
  <img src={icon + pc.files} alt="" draggable="false" />
{:else if icon.startsWith('mdi:')}
  <!-- Home Assistant's icons: a shape that takes the color of the text. -->
  <span style:--i="url(/mdi/{icon.slice(4)}.svg)" aria-hidden="true"></span>
{:else}
  <i class={icon} aria-hidden="true"></i>
{/if}

<style>
  img { width: 1em; height: 1em; object-fit: contain; display: block; }
  i { line-height: 1; }
  span {
    display: block; width: 1.2em; height: 1.2em; background: currentColor;
    -webkit-mask: var(--i) center / contain no-repeat; mask: var(--i) center / contain no-repeat;
  }
</style>
