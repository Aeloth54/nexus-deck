<!-- Until there is something to show: it's being read, or it couldn't be. -->
<script lang="ts">
  import { tr } from '../tr'

  let { text = tr('Reading…'), why = '', again }: { text?: string; why?: string; again: () => unknown } = $props()
</script>

{#if why}<div class="row" role="alert"><p class="bad">{why}</p><button onclick={() => again()}><i class="fa-solid fa-rotate-right"></i> {tr('Try again')}</button></div>
{:else}<p role="status">{text}</p>{/if}
