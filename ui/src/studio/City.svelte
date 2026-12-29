<!-- The city of the weather: one for the deck, the bar and the widgets. -->
<script lang="ts">
  import { tr } from '../tr'
  import { edited, read, save } from './bar.svelte'

  if (!edited.bar) read()
  function set(city: string) {
    edited.bar!.city = city.trim()
    save()
  }
</script>

<label for="nexus-city">{tr('City of the weather')}</label>
<input id="nexus-city" value={edited.bar?.city ?? ''} disabled={!edited.bar} maxlength="80" placeholder={tr('Your city')} onchange={(e) => set(e.currentTarget.value)} />
<p>{tr('The same for the deck, the bar and the widgets.')} {tr('The city name is sent to open-meteo.com.')}</p>
