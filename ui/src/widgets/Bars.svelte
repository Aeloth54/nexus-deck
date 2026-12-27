<!-- What can be heard, from the lowest notes on the left to the highest. -->
<script lang="ts">
  import { hear, type Wave } from './ground.svelte'
  import { fitting, spread, type Look } from './look'

  /** `sample`: in the Studio, where nobody listens. `elsewhere`: Nexus draws it above this page. */
  let { wave, look, sample = false, elsewhere = false }: { wave: Wave; look: Look; sample?: boolean; elsewhere?: boolean } = $props()
  let canvas: HTMLCanvasElement
  const COUNT = 384
  const still = Array.from({ length: COUNT }, (_, i) => {
    const at = i / 8
    return Math.max(0, 28 + 22 * Math.sin(at / 2.7) + 14 * Math.sin(at * 1.9) + 9 * Math.sin(i * 1.3) + 7 * Math.sin(i * 0.47) + (48 - at) / 3)
  })
  let last: number[] = []
  let drawn = ''

  function draw(heard: number[], anew = false) {
    last = heard
    const { width, height } = canvas
    const bars = spread(heard, fitting(wave, look, { w: canvas.clientWidth, h: canvas.clientHeight }), look.gain)
    const each = width / bars.length
    const thick = Math.max(1, (each * look.thick) / 100)
    const gap = Math.max(1, each - thick)
    const tall = Math.max(2, Math.min(thick * 0.6, height / 8))
    const most = Math.max(1, Math.floor((height + gap) / (tall + gap)))
    // What doesn't move by a pixel, or by a block, isn't drawn again.
    const steps = look.style === 'blocks' ? most : height
    const now = bars.map((bar) => Math.round(bar * steps)).join()
    if (now === drawn && !anew) return
    drawn = now
    const pen = canvas.getContext('2d')!
    pen.setTransform(1, 0, 0, look.flip ? -1 : 1, 0, look.flip ? height : 0)
    pen.clearRect(0, 0, width, height)
    const fade = pen.createLinearGradient(0, 0, width, 0)
    fade.addColorStop(0, look.accent)
    fade.addColorStop(1, look.second || look.accent)
    pen.fillStyle = pen.strokeStyle = fade
    pen.lineCap = pen.lineJoin = 'round'
    pen.beginPath()
    if (look.style === 'line') {
      const line = Math.max(2, height * 0.004 * Math.sqrt(look.thick))
      const y = (bar: number) => height - line - bar * (height - line * 2)
      const step = width / Math.max(1, bars.length - 1)
      pen.moveTo(0, y(bars[0]))
      // Through the middle of each stretch: no corners.
      for (let i = 1; i < bars.length; i++) pen.quadraticCurveTo((i - 1) * step, y(bars[i - 1]), (i - 0.5) * step, (y(bars[i - 1]) + y(bars[i])) / 2)
      pen.lineTo(width, y(bars.at(-1)!))
      pen.lineWidth = line
      pen.stroke()
      pen.lineTo(width, height)
      pen.lineTo(0, height)
      pen.globalAlpha = 0.28
      pen.fill()
      pen.globalAlpha = 1
    } else if (look.style === 'ring') {
      const side = Math.min(width, height) / 2
      const inner = side * 0.52
      // The same on both sides, so that it closes without a jump.
      const round = [...bars, ...[...bars].reverse()]
      pen.lineWidth = Math.max(1, (((2 * Math.PI * inner) / round.length) * look.thick) / 100)
      const room = side - inner - pen.lineWidth
      round.forEach((bar, i) => {
        const angle = ((i + 0.5) / round.length) * 2 * Math.PI + Math.PI / 2
        const [x, y] = [Math.cos(angle), Math.sin(angle)]
        const far = inner + Math.max(0.01, bar) * room
        pen.moveTo(width / 2 + x * inner, height / 2 + y * inner)
        pen.lineTo(width / 2 + x * far, height / 2 + y * far)
      })
      pen.stroke()
    } else if (look.style === 'blocks') {
      // Whole columns, then the gaps across all of them: thousands of little blocks would be slow.
      const tops = bars.map((bar) => Math.max(1, Math.round(bar * most)))
      tops.forEach((top, i) => pen.fillRect(i * each + (each - thick) / 2, height - top * (tall + gap) + gap, thick, top * (tall + gap) - gap))
      for (let n = 1; n < Math.max(...tops); n++) pen.clearRect(0, height - n * (tall + gap), width, gap)
    } else {
      bars.forEach((bar, i) => {
        // In silence a thin line stays.
        const tall = Math.max(Math.min(thick, height), bar * height)
        const top = look.style === 'rise' ? height - tall : (height - tall) / 2
        pen.roundRect(i * each + (each - thick) / 2, top, thick, tall, look.style === 'rise' ? [thick / 2, thick / 2, 0, 0] : thick / 2)
      })
      pen.fill()
    }
  }
  $effect(() => {
    if (elsewhere) {
      canvas.width = canvas.height = 1
      last = []
      return
    }
    const watch = new ResizeObserver(() => {
      canvas.width = Math.max(1, Math.round(canvas.clientWidth * devicePixelRatio))
      canvas.height = Math.max(1, Math.round(canvas.clientHeight * devicePixelRatio))
      draw(last.length ? last : sample ? still : new Array(COUNT).fill(0), true)
    })
    watch.observe(canvas)
    const deaf = sample ? undefined : hear(wave, draw)
    return () => (watch.disconnect(), deaf?.())
  })
  $effect(() => {
    void look
    if (last.length) draw(last, true)
  })
</script>

<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas { display: block; width: 100%; height: 100%; }
</style>
