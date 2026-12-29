<!-- Nexus itself: how it starts, its updates and the copies of the settings. -->
<script lang="ts">
  import { tr } from '../tr'
  import { toast } from '../link.svelte'
  import { openMenu } from './context.svelte'
  import Modal from './Modal.svelte'
  import Reading from './Reading.svelte'
  import { api, attempt, forget, load } from './store.svelte'
  import { change, follow, read, restarting, system, when, type Update } from './program.svelte'

  interface Copy { name: string; time: number; changes: string[] | null }

  follow()
  const s = $derived(system.now)
  let copies = $state<Copy[]>([])
  let picked = $state('')
  let asking = $state(false)
  /** Why the copies couldn't be read. */
  let lost = $state('')
  const copy = $derived(copies.find((c) => c.name === picked) ?? copies[0])
  const list = () => api<Copy[]>('backups').then((n) => ((copies = n), (lost = '')), (e) => (lost = e.message))
  list()

  async function restart() {
    if (await attempt(api('system/restart', 'POST'))) restarting()
  }
  async function update(ask: 'check' | 'install') {
    system.busy = true
    const now = await attempt(api<Update>('update', 'POST', { ask }))
    if (now) s!.update = now
    system.busy = false
  }

  async function keep() {
    const answer = await attempt(api<{ new: boolean }>('backups', 'PUT'))
    if (!answer) return
    await list()
    picked = copies[0]?.name ?? ''
    toast(answer.new ? tr('Backup created') : tr('The last backup is already the same as now'))
  }
  async function restore(c: Copy) {
    if (!(await attempt(api('backups', 'POST', { name: c.name })))) return
    forget()
    await attempt(load())
    await list()
    toast(tr('Backup restored. The previous one is still in the list.'))
  }
  async function drop() {
    asking = false
    if (await attempt(api('backups', 'DELETE', { name: copy.name }))) await list()
  }
  async function exportFile(c?: Copy) {
    const answer = await attempt(api<{ done: boolean }>('export', 'POST', c && { name: c.name }))
    if (answer?.done) toast(c ? tr('Backup exported') : tr('Configuration exported'))
  }
  async function importFile() {
    if (!(await attempt(api<{ done: boolean }>('import', 'POST')))?.done) return
    forget()
    await attempt(load())
    await list()
    toast(tr('Configuration imported'))
  }
  function context(e: MouseEvent, c: Copy) {
    picked = c.name
    openMenu(e, [
      { icon: 'fa-solid fa-clock-rotate-left', name: tr('Restore'), run: () => restore(c) },
      { icon: 'fa-solid fa-file-export', name: tr('Export…'), run: () => exportFile(c) },
      null,
      { icon: 'fa-solid fa-trash', name: tr('Delete…'), bad: true, run: () => (asking = true) },
    ])
  }
</script>

<section>
  <header><h1>{tr('System')}</h1></header>
  {#if !s}<Reading text={tr('Reading the settings…')} why={system.why} again={read} />
  {:else}
    <h2>{tr('Startup and language')}</h2>
    <article class="rows">
      {#if s.installed}
        <label><i class="fa-solid fa-power-off"></i><span><b>{tr('Start with Windows')}</b><small>{tr('Nexus starts by itself when you turn on the PC')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.autostart} onchange={change} /></label>
      {/if}
      <label>
        <i class="fa-solid fa-language"></i>
        <span><b>{tr('Language')}</b><small>{tr('Page names and texts you wrote stay as they are. Nexus restarts when you change it')}</small></span>
        <select bind:value={s.language} onchange={change}>
          <option value={null}>{tr('Like Windows')}</option><option value="en">English</option><option value="it">Italiano</option>
        </select>
      </label>
    </article>

    <h2>{tr('Updates')}</h2>
    <article class="rows">
      <div class="line">
        <i class="fa-solid fa-arrows-rotate"></i>
        <span role="status">
          <b>Nexus {s.version}</b>
          <small>
            {#if !s.installed}{tr('This is a test copy: it doesn’t update.')}
            {:else if s.update.installing}{tr('Installing version')} {s.update.version}{tr(': Nexus closes and opens again by itself.')}
            {:else if s.update.error}<em>{s.update.error}</em>
            {:else if s.update.version}{tr('Ready to install: version')} {s.update.version}.
            {:else if s.update.checked}{tr('The latest version.')}{/if}
            {#if s.update.when}{tr('Checked:')} {when(s.update.when)}{/if}
          </small>
        </span>
        {#if s.installed}
          {#if s.update.version}<button class="main" disabled={system.busy || s.update.installing} onclick={() => update('install')}>{tr('Update now')}</button>{/if}
          <button disabled={system.busy || s.update.installing} onclick={() => update('check')}>{system.busy ? tr('One moment…') : tr('Check')}</button>
        {/if}
      </div>
      {#if s.installed}
        <label><i class="fa-solid fa-clock"></i><span><b>{tr('Update automatically')}</b><small>{tr('When the PC has been idle for ten minutes and no game is running')}</small></span><input class="sw" type="checkbox" role="switch" bind:checked={s.auto} onchange={change} /></label>
      {/if}
    </article>
    {#if s.update.news.length}
      <details>
        <summary>{tr('What’s new')}</summary>
        <article class="rows">
          {#each s.update.news as n (n.version)}
            <div class="line"><span><b>{n.version}{n.version === s.version ? tr(', the one you have') : ''}</b><small class="text">{n.text || tr('No notes.')}</small></span></div>
          {/each}
        </article>
      </details>
    {/if}

    <h2>{tr('Backups')}</h2>
    <article class="rows">
      <div class="line">
        <i class="fa-solid fa-clock-rotate-left"></i>
        <span><b>{tr('Copies of your pages and settings')}</b><small>{tr('While you edit, Nexus keeps one every ten minutes at most, up to 30. Then it removes the oldest.')}</small></span>
        <button onclick={keep}>{tr('Back up now')}</button><button onclick={() => exportFile()}>{tr('Export…')}</button><button onclick={importFile}>{tr('Import…')}</button>
      </div>
    </article>
    {#if copy}
      <div class="page">
        <div class="list">
          {#each copies as c (c.name)}
            <button aria-pressed={c === copy} onclick={() => (picked = c.name)} oncontextmenu={(e) => context(e, c)}>{when(c.time)}</button>
          {/each}
        </div>
        <article class="detail">
          <h2>{when(copy.time)}</h2>
          {#if copy.changes === null}<p>{tr('It’s the oldest: there is no earlier backup to compare it with.')}</p>
          {:else if copy.changes.length}
            <p>{tr('Compared with the previous backup:')}</p>
            <ul>{#each copy.changes as c (c)}<li>{c}</li>{/each}</ul>
          {:else}<p>{tr('Same as the previous backup.')}</p>{/if}
          <div class="row">
            <button class="main" onclick={() => restore(copy)}>{tr('Restore')}</button>
            <button onclick={() => exportFile(copy)}>{tr('Export…')}</button>
            <button class="quiet" onclick={() => (asking = true)}>{tr('Delete…')}</button>
          </div>
        </article>
      </div>
    {:else if lost}<Reading why={lost} again={list} />
    {:else}<p>{tr('No backups yet.')}</p>{/if}

    <h2>{tr('If something goes wrong')}</h2>
    <article class="rows">
      {#if s.installed}<div class="line"><i class="fa-solid fa-rotate-right"></i><span><b>{tr('Restart Nexus')}</b><small>{tr('If something stops responding')}</small></span><button onclick={restart}>{tr('Restart')}</button></div>{/if}
      <div class="line"><i class="fa-solid fa-folder-open"></i><span><b>{tr('Nexus files')}</b><small class="path">{s.folder}</small></span><button onclick={() => attempt(api('system/folder', 'POST'))}>{tr('Open the folder')}</button></div>
    </article>
  {/if}
</section>

{#if asking && copy}
  <Modal small title={tr('Delete the backup?')} onclose={() => (asking = false)}>
    <p>{when(copy.time)}{tr('. It can’t be recovered. The current pages stay as they are.')}</p>
    <div class="row"><button class="danger" onclick={drop}>{tr('Delete')}</button><button onclick={() => (asking = false)}>{tr('Cancel')}</button></div>
  </Modal>
{/if}

<style>
  em { font-style: normal; color: var(--bad); }
  .path { overflow-wrap: anywhere; user-select: text; }
  .text { white-space: pre-line; }
  summary { cursor: pointer; color: var(--dim); }
  details article { margin-top: 10px; background: var(--s1); border-radius: var(--r); }
  .page { width: 100%; max-width: var(--wide); display: grid; grid-template-columns: minmax(180px, 260px) minmax(0, 1fr); gap: 10px; align-items: start; }
  .list { background: var(--s1); border-radius: var(--r); padding: 6px; display: grid; gap: 2px; max-height: 300px; overflow-y: auto; }
  .list button { background: none; text-align: left; }
  .list button:hover { background: var(--s2); }
  .list [aria-pressed='true'] { background: var(--s2); color: var(--gold); }
  .detail { background: var(--s1); border-radius: var(--r); padding: 18px; display: grid; gap: 12px; }
  .detail h2 { font-size: 16px; }
  ul { margin: 0; padding-left: 20px; line-height: 1.7; }
</style>
