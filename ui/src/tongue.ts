// The language a question is spoken in: not always the one of the screens.

/** Where English is spoken, among the languages a phone can have. */
const english = new Set(['US', 'GB', 'IE', 'CA', 'AU', 'NZ', 'ZA', 'IN', 'SG', 'PH', 'NG', 'KE', 'GH', 'PK', 'TZ', 'HK'])

/** The phone's language. Many keep the phone in English and speak the language of where they live. */
export function guess(phone: string, nexus: string) {
  try {
    const { language, region } = new Intl.Locale(phone)
    if (!region) return nexus
    if (language !== 'en') return `${language}-${region}`
    if (english.has(region)) return phone
    return `${new Intl.Locale(`und-${region}`).maximize().language}-${region}`
  } catch {
    return nexus
  }
}

/** To choose from. */
export const tongues = ['it-IT', 'en-US', 'en-GB', 'es-ES', 'fr-FR', 'de-DE', 'pt-PT', 'pt-BR', 'nl-NL', 'pl-PL', 'ro-RO', 'sq-AL', 'tr-TR', 'uk-UA', 'ru-RU', 'ja-JP', 'ko-KR', 'zh-CN']

/** Its name, for who reads `reader`. */
export function nameOf(tag: string, reader: string, short = false) {
  const name = new Intl.DisplayNames(reader, { type: 'language' }).of(short ? tag.split('-')[0] : tag) ?? tag
  return name[0].toUpperCase() + name.slice(1)
}
