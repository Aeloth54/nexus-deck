<script lang="ts">
  import { tr } from './tr'
  // Home camera: live video, and meanwhile (or if it can't be had) one photo after another.
  import { pc } from './link.svelte'

  let { entity, full = false }: { entity: string; full?: boolean } = $props()
  const url = $derived(pc.home[entity]?.live)

  let box: HTMLElement
  let video = $state<HTMLVideoElement>()
  let seen = $state(false)
  let awake = $state(!document.hidden)
  // Only what is on screen is watched: the other pages exist but are off to the side.
  const watching = $derived(seen && awake && !!url && (full || !pc.cameraFor))

  let photo = $state('')
  let loaded = $state(false)
  let playing = $state(false)
  let broken = $state(false)
  let timer = 0

  $effect(() => {
    const eye = new IntersectionObserver((e) => (seen = e[e.length - 1].isIntersecting))
    eye.observe(box)
    return () => eye.disconnect()
  })

  const next = () => (photo = `/camera/${url}/photo?${Date.now()}`)
  function after(ms: number) {
    clearTimeout(timer)
    timer = window.setTimeout(next, ms)
  }
  $effect(() => {
    if (!watching || playing) return
    next()
    return () => clearTimeout(timer)
  })

  $effect(() => {
    if (!watching || !video) return
    const screen = video
    let stop = () => {}
    let again = 0
    const start = () => {
      stop = live(screen, () => {
        stop()
        playing = false
        again = window.setTimeout(start, 30_000)
      })
    }
    start()
    return () => {
      clearTimeout(again)
      stop()
      playing = false
    }
  })

  /** Asks Home Assistant for the video through the PC. `lost`: it doesn't start or has stopped. */
  function live(screen: HTMLVideoElement, lost: () => void) {
    let over = false
    const fail = () => {
      if (!over) lost()
    }
    const peer = new RTCPeerConnection()
    const line = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/camera/${url}/video`)
    const limit = window.setTimeout(fail, 12_000)
    const early: RTCIceCandidateInit[] = []
    peer.addTransceiver('video', { direction: 'recvonly' })
    peer.ontrack = (e) => {
      screen.srcObject = new MediaStream([e.track])
      screen.play().catch(() => {})
    }
    peer.onconnectionstatechange = () => {
      if (['failed', 'disconnected', 'closed'].includes(peer.connectionState)) fail()
    }
    screen.onplaying = () => {
      clearTimeout(limit)
      playing = true
    }
    line.onopen = async () => {
      try {
        await peer.setLocalDescription(await peer.createOffer())
        // At home the addresses are found at once: all is sent together.
        if (peer.iceGatheringState !== 'complete')
          await new Promise<void>((done) => {
            peer.onicegatheringstatechange = () => peer.iceGatheringState === 'complete' && done()
            setTimeout(done, 1000)
          })
        if (!over) line.send(peer.localDescription!.sdp)
      } catch {
        fail()
      }
    }
    line.onmessage = async (e) => {
      const m = JSON.parse(e.data)
      try {
        if (m.type === 'answer') {
          await peer.setRemoteDescription({ type: 'answer', sdp: m.answer })
          for (const c of early.splice(0)) await peer.addIceCandidate(c)
        } else if (m.type === 'candidate') {
          const c = typeof m.candidate === 'string' ? { candidate: m.candidate, sdpMLineIndex: 0 } : m.candidate
          if (peer.remoteDescription) await peer.addIceCandidate(c)
          else early.push(c)
        } else if (m.type === 'error') fail()
      } catch {
        fail()
      }
    }
    line.onclose = fail
    return () => {
      over = true
      clearTimeout(limit)
      screen.onplaying = null
      line.close()
      peer.close()
      screen.srcObject = null
    }
  }
</script>

<svelte:document onvisibilitychange={() => (awake = !document.hidden)} />

<div class={['camera', { full }]} bind:this={box}>
  {#if photo}
    <img
      src={photo} alt="" draggable="false" class={{ off: !loaded }}
      onload={() => { loaded = true; broken = false; if (watching && !playing) after(500) }}
      onerror={() => { broken = true; if (watching && !playing) after(4000) }}
    />
  {/if}
  <video bind:this={video} muted playsinline autoplay class={{ off: !playing }}></video>
  {#if !playing && (broken || !loaded)}<span role="status">{broken || !url ? tr('The camera is not responding') : tr('One moment…')}</span>{/if}
</div>

<style>
  .camera { position: absolute; inset: 0; background: #000; }
  img, video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .full img, .full video { object-fit: contain; }
  .off { visibility: hidden; }
  span { position: absolute; inset: 0; display: grid; place-items: center; padding: 8px; text-align: center; font-size: 12px; color: var(--dim); }
</style>
