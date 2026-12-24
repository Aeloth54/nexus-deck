import { tr } from '../tr'
import { api } from './store.svelte'

export interface HomeEntity { id: string; name: string; state: string; level: number | null; says: string; on: boolean; area: string }
export interface Field {
  key: string; name: string; description: string; required: boolean; extra: boolean
  kind: 'text' | 'number' | 'bool' | 'select' | 'color' | 'time' | 'date' | 'json'
  options: { value: string; label: string }[]
  min: number | null; max: number | null; step: number | null; unit: string
}
export interface Command { service: string; name: string; description: string; fields: Field[] }

export const house = $state<{ list: HomeEntity[]; why: string; ready: boolean }>({ list: [], why: '', ready: false })
let asked = 0
/** Asks for the list, at most every ten seconds. */
export function refresh() {
  if (Date.now() - asked < 10_000) return
  asked = Date.now()
  api<HomeEntity[]>('entities').then(
    (list) => Object.assign(house, { list, why: '', ready: true }),
    (e) => { house.why = e.message; asked = 0 },
  )
}

export const kindOf = (id: string) => id.split('.')[0]

// Groups of the list, in the order they are needed: name, icon, Home Assistant kinds.
export const groups: [string, string, string[]][] = [
  [tr('Lights'), 'fa-lightbulb', ['light']],
  [tr('Switches'), 'fa-toggle-on', ['switch', 'input_boolean']],
  [tr('Scenes and scripts'), 'fa-wand-magic-sparkles', ['scene', 'script', 'automation']],
  [tr('Music and TV'), 'fa-tv', ['media_player', 'remote']],
  [tr('Climate'), 'fa-temperature-half', ['climate', 'fan', 'humidifier', 'water_heater']],
  [tr('Blinds and doors'), 'fa-door-open', ['cover', 'valve', 'lock', 'alarm_control_panel']],
  [tr('Robots'), 'fa-robot', ['vacuum', 'lawn_mower']],
  [tr('Buttons'), 'fa-circle-dot', ['button', 'input_button', 'siren']],
  [tr('Values'), 'fa-sliders', ['number', 'input_number', 'select', 'input_select', 'input_text', 'text', 'input_datetime', 'date', 'time', 'datetime', 'counter', 'timer']],
  [tr('Other'), 'fa-ellipsis', []],
]
const only = ['sensor', 'binary_sensor', 'sun', 'zone', 'person', 'device_tracker', 'weather', 'event', 'stt', 'tts', 'wake_word', 'conversation', 'calendar', 'ai_task', 'timer_list', 'image', 'air_quality']
/** It can be commanded, not only read. */
export const usable = (id: string) => !only.includes(kindOf(id))
export const groupOf = (id: string) => groups.find((g) => g[2].includes(kindOf(id))) ?? groups[groups.length - 1]
export const iconOf = (id: string) => `fa-solid ${groupOf(id)[1]}`

/** What a tap does without choosing a command: see `natural` in nexus-links. */
export function natural(id: string): string | null {
  const k = kindOf(id)
  if (['light', 'switch', 'fan', 'input_boolean', 'group', 'humidifier', 'siren', 'climate', 'remote'].includes(k)) return tr('Turn on or off')
  if (['cover', 'valve'].includes(k)) return tr('Open or close')
  const one: Record<string, string> = {
    media_player: tr('Play or pause'), scene: tr('Activate'), script: tr('Start'), button: tr('Press'), input_button: tr('Press'),
    automation: tr('Run now'), lock: tr('Lock or unlock'), vacuum: tr('Start or send to dock'),
  }
  return one[k] ?? null
}

const commands: Record<string, string> = {
  turn_on: tr('Turn on'), turn_off: tr('Turn off'), toggle: tr('Turn on or off'), press: tr('Press'),
  open_cover: tr('Open'), close_cover: tr('Close'), stop_cover: tr('Stop'), set_cover_position: tr('Go to a position'),
  open_cover_tilt: tr('Open the slats'), close_cover_tilt: tr('Close the slats'), stop_cover_tilt: tr('Stop the slats'), set_cover_tilt_position: tr('Tilt the slats'), toggle_cover_tilt: tr('Open or close the slats'),
  open_valve: tr('Open'), close_valve: tr('Close'), stop_valve: tr('Stop'), set_valve_position: tr('Go to a position'),
  lock: tr('Lock'), unlock: tr('Unlock'), open: tr('Unlatch'),
  media_play: tr('Play'), media_pause: tr('Pause'), media_play_pause: tr('Play or pause'), media_stop: tr('Stop'),
  media_next_track: tr('Next track'), media_previous_track: tr('Previous track'), media_seek: tr('Seek'),
  volume_up: tr('Volume up'), volume_down: tr('Volume down'), volume_mute: tr('Muted'), volume_set: tr('Set the volume'),
  select_source: tr('Choose the source'), select_sound_mode: tr('Choose the sound mode'), play_media: tr('Play media'), clear_playlist: tr('Clear the queue'),
  shuffle_set: tr('Shuffle'), repeat_set: tr('Repeat'), join: tr('Join others'), unjoin: tr('Leave the group'), browse_media: tr('Browse media'), search_media: tr('Search media'),
  set_temperature: tr('Set the temperature'), set_hvac_mode: tr('Choose the mode'), set_preset_mode: tr('Choose the preset'), set_fan_mode: tr('Choose the fan mode'), set_humidity: tr('Set the humidity'),
  set_swing_mode: tr('Choose the swing'), set_swing_horizontal_mode: tr('Horizontal swing'),
  set_percentage: tr('Set the speed'), increase_speed: tr('Faster'), decrease_speed: tr('Slower'), oscillate: tr('Oscillate'), set_direction: tr('Change direction'),
  start: tr('Start'), pause: tr('Pause'), stop: tr('Stop'), return_to_base: tr('Return to dock'), locate: tr('Locate'), clean_spot: tr('Clean here'), set_fan_speed: tr('Choose the power'), send_command: tr('Send a command'), dock: tr('Return to dock'), start_mowing: tr('Start'),
  set_value: tr('Set the value'), increment: tr('Increase'), decrement: tr('Decrease'), reset: tr('Reset'), select_option: tr('Choose an option'),
  select_next: tr('Next option'), select_previous: tr('Previous option'), select_first: tr('First option'), select_last: tr('Last option'),
  set_datetime: tr('Set date and time'), trigger: tr('Run now'), cancel: tr('Cancel'), finish: tr('Finish'), change: tr('Change the duration'), learn_command: tr('Learn a command'), delete_command: tr('Delete a command'),
}
// The same name means something else for certain kinds.
const special: Record<string, string> = {
  'scene.turn_on': tr('Activate'), 'script.turn_on': tr('Start'), 'script.turn_off': tr('Stop'), 'script.toggle': tr('Start or stop'),
  'automation.turn_on': tr('Enable'), 'automation.turn_off': tr('Disable'), 'automation.toggle': tr('Enable or disable'),
}
export const commandName = (c: Command, entity: string) =>
  c.service === entity ? tr('Start with values') : (special[c.service] ?? commands[c.service.split('.')[1]] ?? c.name)

const fields: Record<string, string> = {
  brightness_pct: tr('Brightness'), brightness_step_pct: tr('Change brightness by'), brightness: tr('Brightness (0-255)'), brightness_step: tr('Change brightness (0-255)'), color_temp_kelvin: tr('Warm or cool white'), rgb_color: tr('Color'), color_name: tr('Color name'),
  effect: tr('Effect'), transition: tr('Transition time'), flash: tr('Flash'), profile: tr('Profile'), white: tr('White'),
  position: tr('Position'), tilt_position: tr('Tilt'), volume_level: tr('Volume (0 to 1)'), is_volume_muted: tr('Muted'), source: tr('Source'), sound_mode: tr('Sound mode'), seek_position: tr('Point'), shuffle: tr('Random'), repeat: tr('Redo'),
  temperature: tr('Temperature'), target_temp_high: tr('Highest temperature'), target_temp_low: tr('Lowest temperature'), hvac_mode: tr('Mode'), preset_mode: tr('Preset'), fan_mode: tr('Fan'), humidity: tr('Humidity'), swing_mode: tr('Swing'),
  percentage: tr('Speed'), percentage_step: tr('By how much'), oscillating: tr('Oscillate'), direction: tr('Direction'), fan_speed: tr('Power'), value: tr('Value'), option: tr('Option'), cycle: tr('Start over after the last one'), duration: tr('Duration'), code: tr('Code'),
  date: tr('Date'), time: tr('Time'), datetime: tr('Date and time'), command: tr('Command'), params: tr('Parameters'), variables: tr('Values'), skip_condition: tr('Skip the conditions'), stop_actions: tr('Stop the running actions'),
}
export const fieldName = (f: Field) => fields[f.key] ?? f.name
const units: Record<string, string> = { seconds: tr('seconds'), minutes: tr('minutes'), hours: tr('hours') }
export const unitName = (u: string) => units[u] ?? u
