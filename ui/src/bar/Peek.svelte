<!-- The windows of an app, small and alive: Windows draws them over the empty boxes. -->
<script lang="ts">
  import { tr } from '../tr'
  import { act, icons, live, type App, type Task } from './host.svelte'

  let { app, spot, onpick }: { app: App; /** Where the panel is: when it moves the pictures follow it. */ spot: { x: number; y: number }; onpick(): void } = $props()
  let box = $state<HTMLElement>()
  /** With more than these the names are enough. */
  const many = $derived(app.tasks.length > 8)
  const ids = $derived(app.tasks.map((t) => t.id).join())

  $effect(() => {
    void [spot.x, spot.y, ids, many]
    if (!box) return
    const draw = () => live([...box!.querySelectorAll<HTMLElement>('[data-live]')].map((el) => {
      const r = el.getBoundingClientRect()
      return [Number(el.dataset.live), [r.x, r.y, r.width, r.height]]
    }))
    draw()
    // The panel takes its place a moment after it's drawn.
    const watch = new ResizeObserver(draw)
    watch.observe(box)
    return () => watch.disconnect()
  })
  $effect(() => () => live([]))

  function pick(task: Task) {
    act({ t: 'toggle', id: task.id })
    onpick()
  }
  function middle(e: MouseEvent, task: Task) {
    if (e.button !== 1) return
    e.preventDefault()
    act({ t: 'close', id: task.id })
  }
</script>

<div class={['all', { many }]} bind:this={box}>
  {#each app.tasks as task (task.id)}
    <div class={['one', { on: task.active }]}>
      <header>
        <button class="name" onclick={() => pick(task)} onmousedown={(e) => middle(e, task)} title={task.title}>{#if icons[app.path]}<img src={icons[app.path]} alt="" />{/if}<span class={{ away: task.away }}>{task.title}</span></button>
        <button class="x" onclick={() => act({ t: 'close', id: task.id })} aria-label={tr('Close {0}', task.title)}><i class="fa-solid fa-xmark"></i></button>
      </header>
      {#if !many}
        <button class="view" tabindex="-1" aria-hidden="true" onclick={() => pick(task)} onmousedown={(e) => middle(e, task)}>
          {#if icons[app.path]}<img src={icons[app.path]} alt="" />{/if}
          <span data-live={task.id}></span>
        </button>
      {/if}
    </div>
  {/each}
</div>

<style>
  .all { display: flex; flex-wrap: wrap; gap: 4px; }
  .one { width: 230px; padding: 4px; border-radius: 8px; }
  .one:hover { background: var(--s2); }
  .on { box-shadow: inset 0 0 0 1px var(--blue); }
  .many { flex-direction: column; flex-wrap: nowrap; }
  .many .one { width: 100%; }
  header { display: flex; align-items: center; gap: 2px; }
  .name { flex: 1; min-width: 0; height: 28px; padding: 0 6px; display: flex; align-items: center; gap: 8px; text-align: left; }
  .name img { width: 16px; height: 16px; }
  .name span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .name .away { color: var(--dim); }
  .x { width: 28px; height: 28px; color: var(--dim); border-radius: 7px; }
  .x:hover { background: var(--bad); color: var(--on-bad); }
  .view { position: relative; display: grid; place-items: center; width: 100%; height: 130px; border-radius: 6px; background: var(--bg); }
  /* Until the window is drawn over it. */
  .view img { width: 40px; height: 40px; opacity: 0.6; }
  .view span { position: absolute; inset: 4px; }
</style>
