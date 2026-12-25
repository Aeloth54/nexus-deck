<script lang="ts">
  import { clock } from '../clock.svelte'
  import Meter from '../Meter.svelte'
  import { locale, tr } from '../tr'
  import { ai, readAi, removeLine, type Limit, type Plan } from './host.svelte'

  readAi()
  let wrong = $state('')
  async function remove() {
    wrong = await removeLine().then(() => '', String)
    readAi()
  }
  const names: Record<string, string> = { session: tr('5 hours'), week: tr('Week'), day: tr('Day') }
  const at = (seconds: number) => {
    void clock.time
    const time = new Date(seconds * 1000)
    const near = Math.abs(seconds * 1000 - Date.now()) < 20 * 3_600_000
    return time.toLocaleString(locale, near ? { hour: '2-digit', minute: '2-digit' } : { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })
  }
</script>

{#snippet limits(plan: Plan | null)}
  {#each plan?.limits ?? [] as l, i (i)}
    {const limit: Limit = $derived(l)}
    <div class="limit">
      <Meter icon="fa-solid fa-gauge" name={names[limit.name] ?? limit.name} value={Math.round(limit.used)} />
      {#if limit.reset}<small>{tr('Starts again {0}', at(limit.reset))}</small>{/if}
    </div>
  {/each}
  {#if plan}<p>{tr('Read {0}', at(plan.seen))}</p>{/if}
{/snippet}

{#if ai.now}
  {const { claude, antigravity, link, line } = $derived(ai.now)}
  {#if link !== 'missing' || claude}
    <section>
      <h2>Claude</h2>
      {@render limits(claude)}
      {#if link === 'failed'}<p>{tr('Claude Code doesn’t say how much is used. If it’s signed out, open it once and sign in.')}</p>
      {:else if !claude}<p>{tr('One moment…')}</p>{/if}
      {#if line}
        <p>{tr('The line Nexus added to the settings of Claude Code is no longer needed.')}</p>
        <button class="quiet" onclick={remove}>{tr('Remove it')}</button>
      {/if}
      {#if wrong}<p class="wrong" role="alert">{wrong}</p>{/if}
    </section>
  {/if}
  <section>
    <h2>Antigravity</h2>
    {@render limits(antigravity)}
    {#if !antigravity}<p>{tr('Open Antigravity to read its limits.')}</p>{/if}
  </section>
{:else}<p>{tr('One moment…')}</p>{/if}

<style>
  section + section { margin-top: 14px; padding-top: 12px; border-top: 1px solid var(--s3); }
  h2 { font-size: 14px; font-weight: 600; margin-bottom: 8px; }
  .limit { display: grid; gap: 3px; margin-bottom: 10px; }
  small, p { color: var(--dim); }
  p { margin: 4px 0 8px; }
  .wrong { color: var(--gold); }
  button { padding: 7px 12px; border-radius: 7px; background: var(--s2); }
  button:hover { background: var(--s3); }
  .quiet { color: var(--dim); }
</style>
