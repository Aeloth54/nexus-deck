<!-- The first time: what Nexus does, and where to start. -->
<script lang="ts">
  import { tr } from '../tr'
  import { edited, read, save } from './bar.svelte'
  import { samples } from './samples'
  import { connectPhones } from './program.svelte'

  /** From here on the pages are shown. */
  let { onleave }: { onleave: () => void } = $props()
  read()
  function go(page: string) {
    onleave()
    location.hash = page
  }
  function phone() {
    samples()
    go('phone')
    connectPhones()
  }
  function bar() {
    edited.bar!.on = true
    save()
    go('bar')
  }
</script>

<section>
  <header><h1>{tr('Welcome to Nexus')}</h1></header>
  <p>{tr('Where do you want to start? You can add the rest later, from the pages on the left.')}</p>
  <article class="rows">
    <div class="line">
      <i class="fa-solid fa-mobile-screen"></i>
      <span><b>{tr('An old phone as a deck')}</b><small>{tr('Buttons, volumes and music of the PC under your fingers. Nexus prepares a first page, to change as you like. The app is for Android; other phones use the browser.')}</small></span>
      <button class="main" onclick={phone}>{tr('Connect a phone')}</button>
    </div>
    <div class="line">
      <i class="fa-solid fa-window-maximize"></i>
      <span><b>{tr('A bar for the PC')}</b><small>{tr('Apps, a search that finds everything, music, volumes and weather on the edge of the screen. The one of Windows stays.')}</small></span>
      <button disabled={!edited.bar} onclick={bar}>{tr('Turn on the bar')}</button>
    </div>
    <div class="line">
      <i class="fa-solid fa-shapes"></i>
      <span><b>{tr('Widgets on the desktop')}</b><small>{tr('A clock, notes, music, weather, your appointments')}</small></span>
      <button onclick={() => go('widgets')}>{tr('Choose the widgets')}</button>
    </div>
    <div class="line">
      <i class="fa-solid fa-toolbox"></i>
      <span><b>{tr('Only the tools')}</b><small>{tr('Ready texts, scenes, wallpapers, volumes that look after themselves')}</small></span>
      <button onclick={() => go('tools/texts')}>{tr('See the tools')}</button>
    </div>
  </article>
  <button class="quiet" onclick={() => go('pages')}>{tr('Skip, I’ll do it myself')}</button>
</section>
