// The pages of the Windows settings that the search of the bar finds.
import { tr } from '../tr'

export const pages: [string, string][] = [
  ['display', tr('Display')], ['nightlight', tr('Night light')], ['sound', tr('Sound')], ['notifications', tr('Notifications')],
  ['powersleep', tr('Power and sleep')], ['storagesense', tr('Storage')], ['bluetooth', tr('Bluetooth and devices')],
  ['printers', tr('Printers and scanners')], ['mousetouchpad', tr('Mouse')], ['typing', tr('Keyboard and typing')],
  ['network-status', tr('Network and internet')], ['network-wifi', tr('Wi-Fi')], ['network-ethernet', tr('Ethernet')], ['network-vpn', tr('VPN')],
  ['personalization-background', tr('Desktop background')], ['colors', tr('Colors')], ['themes', tr('Themes')], ['lockscreen', tr('Lock screen')],
  ['taskbar', tr('Windows taskbar')], ['appsfeatures', tr('Installed apps')], ['defaultapps', tr('Default apps')], ['startupapps', tr('Apps that start with Windows')],
  ['dateandtime', tr('Date and time')], ['regionlanguage', tr('Language and region')], ['gaming-gamemode', tr('Game mode')],
  ['privacy-microphone', tr('Microphone permissions')], ['privacy-webcam', tr('Camera permissions')], ['windowsupdate', tr('Windows Update')], ['about', tr('About this PC')],
]

/** The pages of the Studio, with other words they may be looked for with after the slash. */
export const studio: [string, string][] = [
  ['pages', tr('Pages of the deck/buttons tiles')], ['phone', tr('Phone/deck connect QR touchpad')], ['bar', tr('Bar/taskbar start menu')],
  ['bar/windows', tr('Places for the windows/snap')], ['widgets', tr('Widgets/desktop')], ['screens', tr('Wallpapers/screens background')],
  ['screens/arrangement', tr('Arrangement of the screens/mouse monitors')], ['audio', tr('Audio/volumes groups output')], ['audio/fader', tr('Faders/mixer')],
  ['scenes', tr('Scenes')], ['tools', tr('Shortcuts/tools keys')], ['tools/texts', tr('Ready texts/snippets')], ['games', tr('Games and apps/profiles time')],
  ['themes', tr('Themes of Nexus/colors dark light black')],
  ['links', tr('Connections/Home Assistant Spotify OBS calendar AI')], ['system', tr('Nexus settings/backups updates language')],
]
