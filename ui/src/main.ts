import { mount, unmount } from 'svelte'
import './app.css'
import Deck from './Deck.svelte'
import Install from './Install.svelte'
import { stranger } from './link.svelte'

const target = document.body
const deck = () => mount(Deck, { target })

if (stranger()) {
  const page = mount(Install, {
    target,
    props: {
      browser() {
        void unmount(page)
        deck()
      },
    },
  })
} else deck()
