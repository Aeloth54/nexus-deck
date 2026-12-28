// The items that can be put on a page.
import { tr } from '../tr'
import type { Btn } from './store.svelte'

export interface Kind {
  id: string
  name: string
  icon: string
  make: Partial<Btn>
}
const button = (id: string, name: string, icon: string, actionType: string, actionValue = ''): Kind => ({
  id, name, icon: `fa-solid fa-${icon}`,
  make: { name, icon: `fa-solid fa-${icon}`, elementType: 'button', actionType, actionValue },
})
const widget = (elementType: string, name: string, icon: string, w: number, h: number, more: Partial<Btn> = {}): Kind => ({
  id: elementType, name, icon: `fa-solid fa-${icon}`,
  make: { name, icon: `fa-solid fa-${icon}`, elementType, w, h, ...more },
})

interface Group { title: string; kinds: Kind[] }
const shelf = (title: string, groups: Group[]) => ({ title, groups, kinds: groups.flatMap((g) => g.kinds) })

export const library = [
  shelf(tr('Buttons#on the pages'), [
    {
      title: tr('Apps and sites'),
      kinds: [
        button('app', 'App', 'rocket', 'exe'),
        button('url', tr('Website'), 'globe', 'url'),
        button('open_folder', tr('Open folder'), 'folder-open', 'open_folder'),
        button('keys', tr('Shortcut'), 'keyboard', 'keys'),
      ],
    },
    {
      title: 'PC',
      kinds: [
        button('system', 'Windows', 'desktop', 'system', 'lock'),
        button('wifi', 'Wi-Fi', 'wifi', 'system', 'toggle_wifi'),
        { id: 'bluetooth', name: 'Bluetooth', icon: 'fa-brands fa-bluetooth-b', make: { name: 'Bluetooth', icon: 'fa-brands fa-bluetooth-b', elementType: 'button', actionType: 'system', actionValue: 'toggle_bluetooth' } },
        button('wallpapers', tr('Change wallpapers'), 'images', 'wallpapers', 'next'),
        button('scene', tr('Scene'), 'clapperboard', 'scene'),
      ],
    },
    {
      title: tr('Home and music'),
      kinds: [
        button('home_assistant', tr('Home'), 'lightbulb', 'home_assistant'),
        button('spotify', 'Spotify', 'heart', 'system', 'spotify_like'),
      ],
    },
    {
      title: tr('Pages and actions'),
      kinds: [
        button('page', tr('Go to page'), 'arrow-right', 'change_page'),
        { id: 'folder', name: tr('Folder'), icon: 'fa-solid fa-folder', make: { name: tr('Folder'), icon: 'fa-solid fa-folder', elementType: 'folder', folder: { rows: 3, cols: 4, buttons: [] } } },
        button('sequence', tr('Macro'), 'list-check', 'sequence'),
      ],
    },
  ]),
  shelf(tr('Widgets'), [
    {
      title: tr('Sound'),
      kinds: [
        widget('category_volume', 'Volume', 'volume-high', 2, 1, { widgetData: 'master' }),
        widget('media', tr('Music'), 'music', 3, 2),
        widget('lyrics', tr('Lyrics'), 'align-center', 3, 2),
        widget('audio_output', tr('Audio output'), 'headphones', 1, 1),
        widget('audio_input', tr('Microphone'), 'microphone', 1, 1),
      ],
    },
    {
      title: 'PC',
      kinds: [
        { ...widget('category_volume', tr('Brightness'), 'sun', 2, 1, { widgetData: 'light:*' }), id: 'light' },
        widget('sys_stat', tr('PC sensors'), 'microchip', 2, 1, { widgetData: 'cpu' }),
        widget('battery', tr('Batteries'), 'battery-half', 2, 2),
        widget('wallpaper', tr('PC wallpaper'), 'image', 2, 2),
        widget('touchpad', 'Touchpad', 'computer-mouse', 1, 1),
      ],
    },
    {
      title: tr('Day and time'),
      kinds: [
        widget('weather', tr('Weather'), 'cloud-sun', 2, 1),
        widget('calendar', tr('Calendar'), 'calendar', 3, 3),
        widget('hours', tr('Time at the PC'), 'hourglass-end', 3, 2),
        widget('timer', 'Timer', 'hourglass-half', 2, 1, { widgetData: '5' }),
        widget('stopwatch', tr('Stopwatch'), 'stopwatch', 2, 1),
      ],
    },
    {
      title: tr('More#widgets'),
      kinds: [
        widget('ask', tr('Ask the AI'), 'wand-magic-sparkles', 1, 1),
        widget('dictate', tr('Dictate'), 'microphone-lines', 1, 1),
        widget('game_session', tr('Game session'), 'gamepad', 3, 2),
        { id: 'printer', name: tr('3D printer'), icon: 'mdi:printer-3d', make: { name: tr('3D printer'), icon: 'mdi:printer-3d', elementType: 'printer', w: 2, h: 1 } },
        widget('dice', tr('Dice'), 'dice', 1, 1, { widgetData: '6' }),
      ],
    },
  ]),
]

export const actions: [string, string][] = [
  ['exe', tr('Open an app or a file')],
  ['url', tr('Open a website')],
  ['open_folder', tr('Open a folder')],
  ['keys', tr('Keyboard shortcut')],
  ['game_keys', tr('Keys for a game')],
  ['type_text', tr('Type a text')],
  ['system', tr('Windows or Spotify action')],
  ['wallpapers', tr('Screen wallpapers')],
  ['scene', tr('Start a scene')],
  ['change_page', tr('Go to a page')],
  ['home_assistant', 'Home Assistant'],
  ['obs', 'OBS'],
  ['cycle_audio_device', tr('Next audio output')],
  ['cmd', tr('Command')],
  ['powershell', tr('PowerShell command')],
  ['sequence', tr('Macro')],
]

export const systems: [string, string][] = [
  ['lock', tr('Lock the PC')], ['sleep', tr('Sleep')], ['shutdown', tr('Turn off')], ['restart', tr('Restart')], ['sign_out', tr('Sign out of Windows')],
  ['monitor_off', tr('Turn off the monitors')], ['keep_awake', tr('Keep the PC awake, or not')], ['empty_recycle_bin', tr('Empty the recycle bin')], ['show_desktop', tr('Show the desktop')],
  ['screenshot', tr('Screenshot')], ['screen_text', tr('Copy text from the screen')], ['screen_color', tr('Pick a color from the screen')], ['task_manager', tr('Task manager')], ['settings', tr('Settings')], ['file_explorer', tr('File Explorer')],
  ['toggle_wifi', tr('Wi-Fi: turn on or off')], ['toggle_bluetooth', tr('Bluetooth: turn on or off')],
  ['toggle_mic_mute', tr('Mute the microphone')], ['toggle_master_mute', tr('Mute everything')],
  ['media_play_pause', tr('Music: pause')], ['media_next', tr('Music: next')], ['media_prev', tr('Music: previous')],
  ['close_game', tr('Close the game')], ['spotify_like', tr('Spotify: like or unlike')], ['spotify_recent', tr('Spotify: choose what to listen to')],
  ['screen_on', tr('Turn on the phone screen')], ['screen_off', tr('Turn off the phone screen')],
]

/** Italian words to search the icons, whose names are English. */
export const words: Record<string, string> = {
  casa: 'house', luce: 'lightbulb', lampadina: 'lightbulb', gioco: 'gamepad', musica: 'music', cartella: 'folder', volume: 'volume',
  microfono: 'microphone', cuffie: 'headphones', cassa: 'speaker', altoparlante: 'volume', schermo: 'display', computer: 'computer', telefono: 'phone mobile',
  porta: 'door', chiave: 'key', lucchetto: 'lock', blocca: 'lock', spegni: 'power', cestino: 'trash', cuore: 'heart', stella: 'star',
  sole: 'sun', luna: 'moon', nuvola: 'cloud', pioggia: 'rain', neve: 'snow', temperatura: 'temperature', ventola: 'fan', fuoco: 'fire', acqua: 'water droplet',
  auto: 'car', aereo: 'plane', treno: 'train', bici: 'bicycle', persona: 'user', gente: 'users', messaggio: 'message comment', posta: 'envelope',
  calendario: 'calendar', orologio: 'clock', tempo: 'clock hourglass', cerca: 'magnifying', lente: 'magnifying', impostazioni: 'gear', ingranaggio: 'gear',
  freccia: 'arrow', su: 'up', giu: 'down', destra: 'right', sinistra: 'left', video: 'video film', foto: 'camera image', immagine: 'image', libro: 'book',
  scuola: 'school graduation', lavoro: 'briefcase', soldi: 'money coins', banca: 'bank', carrello: 'cart', cibo: 'utensils burger', caffe: 'mug', pizza: 'pizza',
  cane: 'dog', gatto: 'cat', albero: 'tree', fiore: 'flower seedling', dado: 'dice', spada: 'sword khanda', scudo: 'shield', teschio: 'skull', bomba: 'bomb',
  mirino: 'crosshairs', razzo: 'rocket', robot: 'robot', tastiera: 'keyboard', stampante: 'print', disco: 'disk hard-drive compact-disc', scheda: 'microchip sd-card',
  rete: 'network wifi globe', televisore: 'tv', tv: 'tv', letto: 'bed', divano: 'couch', bagno: 'bath shower toilet', cucina: 'kitchen utensils',
  modifica: 'pen', matita: 'pencil', copia: 'copy clone', incolla: 'paste', salva: 'floppy', scarica: 'download', carica: 'upload', ferma: 'stop', pausa: 'pause', avvia: 'play',
}
