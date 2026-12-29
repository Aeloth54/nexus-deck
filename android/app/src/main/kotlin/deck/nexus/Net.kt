package deck.nexus

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.SocketTimeoutException

/** Finding and turning on PCs. It blocks: never on the UI thread. */
class Net(context: Context, private val me: String) {
    private val network = context.getSystemService(ConnectivityManager::class.java)

    /** Asks the whole network, and the addresses already known, who has Nexus. */
    fun find(known: List<Pc>, wait: Int, answer: (Seen) -> Unit) {
        val places = everyone().map { InetSocketAddress(it, PORT) } + known.map { InetSocketAddress(it.ip, it.port) }
        ask(places, known, wait) {
            answer(it)
            false
        }
    }

    /** Does the PC answer right now? Returns its current data. */
    fun check(pc: Pc): Seen? {
        var found: Seen? = null
        ask(listOf(InetSocketAddress(pc.ip, pc.port)), listOf(pc), 1500) {
            if (it.answersFor(pc)) found = it
            found != null
        }
        return found
    }

    /** Who has Nexus at that address, for when the search on the whole network can't get there. */
    fun at(ip: String, port: Int, known: List<Pc>): Seen? {
        var found: Seen? = null
        ask(listOf(InetSocketAddress(ip, port)), known, 2500) {
            if (it.pc.ip == ip) found = it
            found != null
        }
        return found
    }

    /**
     * Everything goes through the home network, even when Android would rather use the mobile one:
     * it does so when the Wi-Fi has no Internet, as after a power cut.
     */
    fun stayHome() {
        val home = NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_WIFI)
            .addTransportType(NetworkCapabilities.TRANSPORT_ETHERNET).build()
        network.registerNetworkCallback(home, staying)
    }

    fun leave() {
        network.unregisterNetworkCallback(staying)
        network.bindProcessToNetwork(null)
    }

    private val staying = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(found: Network) {
            network.bindProcessToNetwork(found)
        }

        override fun onLost(lost: Network) {
            if (network.boundNetworkForProcess == lost) network.bindProcessToNetwork(null)
        }
    }

    /** `false` if the signal couldn't leave the phone. */
    fun wake(pc: Pc): Boolean {
        val packet = pc.mac?.let(::wakePacket) ?: return false
        var sent = false
        try {
            DatagramSocket().use { socket ->
                socket.broadcast = true
                // UDP guarantees nothing: three times, on every address of the network.
                repeat(3) {
                    // Also straight to its last address: some routers don't pass on what is for everyone.
                    for (place in everyone() + InetAddress.getByName(pc.ip)) {
                        try {
                            socket.send(DatagramPacket(packet, packet.size, place, 9))
                            sent = true
                        } catch (_: IOException) {
                        }
                    }
                    Thread.sleep(100)
                }
            }
        } catch (_: IOException) {
        }
        return sent
    }

    private fun ask(places: List<InetSocketAddress>, known: List<Pc>, wait: Int, answer: (Seen) -> Boolean) {
        // A new number every time: an answer recorded earlier is worthless.
        val nonce = newId()
        val question = "$QUESTION $nonce $me".toByteArray()
        try {
            DatagramSocket().use { socket ->
                socket.broadcast = true
                val end = System.nanoTime() + wait * 1_000_000L
                var again = 0L
                val buffer = ByteArray(512)
                while (true) {
                    val now = System.nanoTime()
                    val left = (end - now) / 1_000_000
                    if (left <= 0) return
                    // A packet can get lost: ask again every half second.
                    if (now >= again) {
                        again = now + 500_000_000
                        for (place in places) {
                            try {
                                socket.send(DatagramPacket(question, question.size, place))
                            } catch (_: IOException) {
                            }
                        }
                    }
                    socket.soTimeout = minOf(left, 250L).toInt().coerceAtLeast(1)
                    val packet = DatagramPacket(buffer, buffer.size)
                    try {
                        socket.receive(packet)
                    } catch (_: SocketTimeoutException) {
                        continue
                    }
                    val ip = packet.address.hostAddress ?: continue
                    val seen = Seen.read(String(buffer, 0, packet.length), ip, nonce, known) ?: continue
                    if (answer(seen)) return
                }
            }
        } catch (_: IOException) {
        }
    }

    /** The addresses that reach everyone: the general one and that of the home network. */
    private fun everyone(): List<InetAddress> {
        val all = mutableListOf(InetAddress.getByAddress(ByteArray(4) { -1 }))
        val links = (network.boundNetworkForProcess ?: network.activeNetwork)?.let(network::getLinkProperties)?.linkAddresses.orEmpty()
        for (link in links) {
            val own = link.address as? Inet4Address ?: continue
            if (link.prefixLength !in 1..30) continue
            all += InetAddress.getByAddress(broadcast(own.address, link.prefixLength))
        }
        return all
    }

    companion object {
        /** The same in the engine: `crates/nexus-app/src/discover.rs` and `engine.rs`. */
        private const val QUESTION = "nexus?2"
        const val PORT = 8100
    }
}

fun broadcast(address: ByteArray, prefix: Int) = ByteArray(4) {
    val host = 0xFF ushr (prefix - it * 8).coerceIn(0, 8)
    (address[it].toInt() or host).toByte()
}
