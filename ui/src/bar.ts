import { mount } from 'svelte'
import './app.css'
import Bar from './Bar.svelte'
import Desks from './bar/Desks.svelte'

mount(location.search === '?desks' ? Desks : Bar, { target: document.body })
