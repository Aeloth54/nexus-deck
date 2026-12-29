<!-- Who answers the questions written in the search. -->
<script lang="ts">
  import { tr } from '../tr'
  import type { Id, Mind, Minds } from '../bar/minds.svelte'
  import Reading from './Reading.svelte'
  import { api, attempt } from './store.svelte'

  let now = $state<Minds | null>(null)
  let key = $state('')
  let busy = $state(false)
  let why = $state('')
  const read = () => api<Minds>('ask').then((n) => ((now = n), (why = '')), (e) => (why = e.message))
  $effect(() => void read())
  const save = () => attempt(api('ask', 'PUT', now!.chosen))
  function choose(id: Id | null) {
    now!.chosen.favorite = id
    save()
  }
  async function keep(value: string) {
    busy = true
    await attempt(api('links', 'PUT', { claude_key: value }))
    key = ''
    busy = false
    await read()
  }
  const where: Record<Id, string> = {
    claude: tr('It needs an API key of Claude'),
    codex: tr('It needs Codex, the command of ChatGPT'),
    antigravity: tr('It needs the command of Antigravity'),
    ollama: tr('Ollama is closed, or has no models yet'),
  }
  const ready: Record<Id, string> = {
    claude: tr('Ready'),
    codex: tr('Ready, with the Codex of this PC'),
    antigravity: tr('Ready, with the Antigravity of this PC'),
    ollama: tr('Ready, and what you write stays on this PC'),
  }
  /** Some models of Ollama run on its servers. */
  const away = (m: Mind) => m.id === 'ollama' && /[-:]cloud$/.test(now?.chosen.ollama ?? m.models[0]?.[0] ?? '')
</script>

<h3>{tr('In the search')}</h3>
<p>{tr('Write a question in the search of the Win key and choose “Ask”: the answer arrives there. Nothing is sent before you press Enter on that row.')} {tr('For a selected text there is Win+Q, and for a piece of the screen Win+Shift+Q, to turn on in Tools.')}</p>
{#if now}
  <p>{now.list.some((m) => m.tools) ? tr('Claude can look on the web and use Nexus, as far as the switches below allow: the weather, your appointments, the PC and the home.') : tr('With the first switch below it also knows the weather.')}</p>
  <div class="rows" role="radiogroup" aria-label={tr('Who answers')}>
    <label><input type="radio" name="mind" checked={!now.chosen.favorite} onchange={() => choose(null)} /><span><b>{tr('Nobody')}</b><small>{tr('The search asks no AI')}</small></span></label>
    {#each now.list as m (m.id)}
      <label>
        <input type="radio" name="mind" checked={now.chosen.favorite === m.id} disabled={!m.ready && now.chosen.favorite !== m.id} onchange={() => choose(m.id)} />
        <span><b>{m.name}</b><small>{!m.ready ? where[m.id] : away(m) ? tr('Ready, but this model runs on the servers of Ollama') : ready[m.id]}</small></span>
        {#if m.ready && m.models.length && (m.id === 'claude' || m.id === 'ollama')}
          {const id = $derived(m.id)}
          <select aria-label={tr('Model of {0}', m.name)} value={now.chosen[id] ?? m.models[0][0]} onchange={(e) => ((now!.chosen[id] = e.currentTarget.value), save())}>
            {#each m.models as [value, name] (value)}<option {value}>{name}</option>{/each}
          </select>
        {/if}
      </label>
    {/each}
  </div>
  <form onsubmit={(e) => (e.preventDefault(), keep(key))}>
    <label for="claude-key">{tr('API key of Claude')}</label>
    <input id="claude-key" type="password" autocomplete="off" spellcheck="false" bind:value={key} placeholder={now.key ? tr('Saved, type here to change it') : 'sk-ant-…'} />
    <button class="main" disabled={busy || !key.trim()}>{tr('Save')}</button>
    {#if now.key}<button type="button" disabled={busy} onclick={() => keep('')}>{tr('Remove')}</button>{/if}
  </form>
  <p>{tr('With the key, each question is paid to Anthropic by how much it’s used.')}</p>
{:else}<Reading text={tr('One moment…')} {why} again={read} />{/if}

<style>
  h3 { font-size: 13px; font-weight: 500; color: var(--dim); margin-top: 4px; }
  .rows label { justify-content: flex-start; gap: 14px; }
  .rows span { flex: 1; }
  input[type='radio'] { width: 18px; height: 18px; accent-color: var(--gold); flex: none; }
  b { font-weight: 600; }
  form { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  form input { flex: 1; min-width: 200px; }
</style>
