package deck.nexus

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/**
 * A PC with Nexus. `mac` is needed to turn it on, `app` is the version of the app it offers, `key`
 * the key given when the phone was approved.
 */
data class Pc(
    val id: String,
    val name: String,
    val ip: String,
    val port: Int,
    val mac: String?,
    val app: Int = 0,
    val key: String? = null,
) {
    val origin get() = "http://$ip:$port"

    /** Never the key in an error message or in the log. */
    override fun toString() = "$name $origin"

    fun toJson(): JSONObject = JSONObject()
        .put("id", id).put("name", name).put("ip", ip).put("port", port).put("mac", mac).put("app", app).put("key", key)

    companion object {
        private val ID = Regex("[0-9a-f]{16}")

        fun list(text: String?): List<Pc> = try {
            val all = JSONArray(text ?: "[]")
            (0 until all.length()).mapNotNull { i ->
                all.optJSONObject(i)?.let { read(it, it.optString("ip"))?.copy(key = it.optString("key").ifEmpty { null }) }
            }
        } catch (_: JSONException) {
            emptyList()
        }

        internal fun read(from: JSONObject, ip: String): Pc? {
            val id = from.optString("id")
            val port = from.optInt("port")
            if (!ID.matches(id) || port !in 1..65535 || ip.isEmpty()) return null
            val mac = if (from.isNull("mac")) null else from.optString("mac").takeIf { macBytes(it) != null }
            return Pc(id, from.optString("name").take(40).ifBlank { "PC" }, ip, port, mac, from.optInt("app"))
        }
    }
}

/** An answer to the search. `sure`: it's really the PC that had approved this phone. */
data class Seen(val pc: Pc, val sure: Boolean) {
    /**
     * Can it be believed to be `old`? From the same address, yes: at worst it has forgotten the
     * phone, and then it asks again. From a new address it must prove it, or anyone on the network
     * could take its place.
     */
    fun answersFor(old: Pc) = pc.id == old.id && (sure || old.key == null || pc.origin == old.origin)

    companion object {
        /** The address is the one the answer really comes from. */
        fun read(text: String, ip: String, nonce: String, known: List<Pc>): Seen? = try {
            JSONObject(text).takeIf { it.optInt("nexus") == 2 }?.let { from ->
                Pc.read(from, ip)?.let { pc ->
                    val key = known.find { it.id == pc.id }?.key
                    val signed = "here:$nonce:${pc.id}:$ip:${pc.port}:${pc.mac.orEmpty()}:${pc.app}"
                    Seen(pc, key != null && same(sign(key, signed), from.optString("proof")))
                }
            }
        } catch (_: JSONException) {
            null
        }
    }
}

/** As in the engine (`phones.rs`): HMAC-SHA256 in hexadecimal. */
fun sign(key: String, text: String): String {
    val mac = Mac.getInstance("HmacSHA256")
    mac.init(SecretKeySpec(key.toByteArray(), "HmacSHA256"))
    return mac.doFinal(text.toByteArray()).joinToString("") { "%02x".format(it) }
}

private fun same(a: String, b: String) = MessageDigest.isEqual(a.toByteArray(), b.toByteArray())

/** 32 random hexadecimal digits. */
fun newId(): String = ByteArray(16).also(SecureRandom()::nextBytes).joinToString("") { "%02x".format(it) }

/**
 * The known PCs after an answer: address and name update by themselves, if it's really it. If this
 * time the PC can't tell its network card, the earlier one stays.
 */
fun List<Pc>.updated(seen: Seen): List<Pc> = map {
    if (!seen.answersFor(it) || (it.key != null && !seen.sure)) it
    else seen.pc.copy(mac = seen.pc.mac ?: it.mac, key = it.key)
}

/** An address written by hand, such as `192.168.1.20` or `192.168.1.20:8100`. Only those of a home network. */
fun placeOf(text: String, port: Int): Pair<String, Int>? {
    val (ip, own) = text.trim().removePrefix("http://").removeSuffix("/").split(':').let {
        if (it.size > 2) return null
        it[0] to if (it.size == 2) (it[1].toIntOrNull() ?: return null) else port
    }
    val parts = ip.split('.').map { if (it.length in 1..3 && it.all(Char::isDigit)) it.toInt() else return null }
    if (parts.size != 4 || parts.any { it > 255 } || own !in 1..65535) return null
    val home = parts[0] == 10 || (parts[0] == 172 && parts[1] in 16..31) || (parts[0] == 192 && parts[1] == 168) ||
        (parts[0] == 100 && parts[1] in 64..127)
    return if (home) parts.joinToString(".") to own else null
}

fun macBytes(mac: String): ByteArray? {
    val parts = mac.split(':').map { if (it.length == 2) it.toIntOrNull(16) else null }
    if (parts.size != 6 || parts.any { it == null }) return null
    return ByteArray(6) { parts[it]!!.toByte() }
}

/** The signal that turns on a PC: six FFs, then its network card sixteen times. */
fun wakePacket(mac: String): ByteArray? {
    val address = macBytes(mac) ?: return null
    return ByteArray(102) { if (it < 6) 0xFF.toByte() else address[it % 6] }
}
