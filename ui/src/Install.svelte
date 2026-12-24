<script lang="ts">
  // What a new Android phone sees first: the app, or this same page in the browser.
  import { tr } from './tr'

  let { browser }: { browser: () => void } = $props()
  let taken = $state(false)
  /** For when the browser refuses a download from the PC, which has no HTTPS. */
  const ELSEWHERE = 'https://github.com/Aeloth54/nexus-deck/releases/latest/download/Nexus.apk'
</script>

<main>
  <div>
    <h1>{tr('Nexus on this phone')}</h1>
    {#if taken}
      <ol>
        <li><b>{tr('Open the downloaded file')}</b><small>{tr('Nexus.apk, in the notifications or in the downloads')}</small></li>
        <li><b>{tr('Confirm the installation')}</b><small>{tr('Android asks whether this browser may install apps, and can say it doesn’t know this one: it comes from your PC, not from the Play Store')}</small></li>
        <li><b>{tr('Open Nexus')}</b><small>{tr('It finds the PC by itself. In the Studio, approve the number you see on the phone')}</small></li>
      </ol>
      <p>{tr('Nothing downloaded?')} <a href="/app/nexus.apk" download="Nexus.apk">{tr('Try again')}</a> {tr('or')} <a href={ELSEWHERE}>{tr('get it from GitHub')}</a></p>
    {:else}
      <a class="go" href="/app/nexus.apk" download="Nexus.apk" onclick={() => (taken = true)}>
        <b>{tr('Install the app')}</b>
        <small>{tr('Full screen, finds your PCs, turns them on and updates from the PC. For Android 11 or later')}</small>
      </a>
      <p>{tr('Already installed? Open it from the phone’s apps.')}</p>
    {/if}
    <button onclick={browser}>{tr('Use it in the browser')}</button>
  </div>
</main>

<style>
  main { height: 100%; overflow-y: auto; display: grid; padding: 24px; user-select: text; }
  div { margin: auto; width: 100%; max-width: 440px; display: grid; gap: 16px; }
  h1 { font-size: 22px; font-weight: 600; }
  small { display: block; margin-top: 4px; font-size: 14px; line-height: 1.45; }
  .go { padding: 16px 18px; border-radius: var(--r); background: var(--gold); color: var(--bg); text-decoration: none; }
  .go b { font-size: 17px; }
  ol { margin: 0; padding: 0 0 0 22px; display: grid; gap: 14px; line-height: 1.4; }
  li::marker { color: var(--gold); font-weight: 600; }
  li small, p { color: var(--dim); }
  p { line-height: 1.9; }
  p a { color: var(--gold); }
  button { height: 48px; border-radius: var(--r); background: var(--s2); }
</style>
