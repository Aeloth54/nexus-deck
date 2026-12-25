<!-- Alt+Tab: the open windows from the last one used, small and alive. The keys arrive from the program. -->
<script lang="ts">
  import { tr } from '../tr'
  import { act, icons, live, wantIcon, type Task } from './host.svelte'

  let { tasks, on, spot }: { tasks: Task[]; on: number; /** Where the panel is: when it moves the pictures follow it. */ spot: { x: number; y: number } } = $props()
  let box = $state<HTMLElement>()
  /** With more than these the names are enough. */
  const many = $derived(tasks.length > 15)
  const ids = $derived(tasks.map((t) => t.id).join())
  $effect(() => tasks.forEach((t) => wantIcon(t.path)))

  $effect(() => {
    void [spot.x, spot.y, ids, many]
    if (!box) return
    const draw = () => live([...box!.querySelectorAll<HTMLElement>('[data-live]')].map((el) => {
      const r = el.getBoundingClientRect()
      return [Number(el.dataset.live), [r.x, r.y, r.width, r.height]]
    }))
    draw()
    const watch = new ResizeObserver(draw)
    watch.observe(box)
    return () => watch.disconnect()
  })
  $effect(() => () => live([]))
</script>

<div class={['all', { many, small: tasks.length > 8 }]} bind:this={box} role="listbox" aria-label={tr('Open windows')}>
  {#each tasks as task (task.id)}
    <button class={{ on: task.id === on }} role="option" aria-selected={task.id === on} title={task.title} onmousedown={(e) => (e.preventDefault(), e.button === 0 && act({ t: 'switched', id: task.id }))}>
      <span class="name">{#if icons[task.path]}<img src={icons[task.path]} alt="" />{:else}<i class="fa-solid fa-window-maximize"></i>{/if}<b>{task.title}</b></span>
      {#if !many}<span class="view">{#if icons[task.path]}<img src={icons[task.path]} alt="" />{/if}{#if !task.away}<span data-live={task.id}></span>{/if}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .all { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px; }
  button { width: 250px; padding: 6px; border-radius: 9px; text-align: left; }
  .small button { width: 210px; }
  .many button { width: 260px; }
  .on { background: var(--s2); outline: 2px solid var(--blue); outline-offset: -2px; }
  .name { height: 28px; padding: 0 4px; display: flex; align-items: center; gap: 8px; }
  .name img { width: 18px; height: 18px; }
  .name i { color: var(--dim); }
  b { font-weight: 600; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .view { position: relative; display: grid; place-items: center; height: 142px; border-radius: 6px; background: var(--bg); }
  .small .view { height: 116px; }
  /* Until the window is drawn over it, or if it's minimized. */
  .view img { width: 44px; height: 44px; opacity: 0.6; }
  .view span { position: absolute; inset: 4px; }
</style>
