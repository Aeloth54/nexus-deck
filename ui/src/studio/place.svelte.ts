// Where the Studio is: the page and, after a slash, the part of it. A link can open both.
class Place {
  page = $state('')
  part = $state('')
  constructor() {
    this.read()
  }
  read = () => ([this.page, this.part] = [...location.hash.slice(1).split('/'), ''])
}
export const place = new Place()

/** The open part of a page with tabs: links, and undoing something, can change it. */
export function parts<T extends string>(page: string, all: readonly T[], first = all[0]) {
  let now = $state<T>(first)
  $effect.pre(() => {
    if (place.page === page && all.includes(place.part as T)) now = place.part as T
  })
  return {
    get now() {
      return now
    },
    set now(part: T) {
      now = part
      history.replaceState(null, '', `#${page}/${part}`)
      place.part = part
    },
  }
}
