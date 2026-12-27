package deck.nexus

import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

/** Texts, links and files between the phone and a PC. It blocks: never on the UI thread. */
class Give(private val context: Context, private val me: String) {
    /** Said by the PC: `off`, `stranger`, or words for the user. */
    class Refused(val why: String) : IOException(why)

    fun text(pc: Pc, text: String) {
        val body = text.toByteArray()
        if (body.size > TEXT_MOST) throw Refused("long")
        val nonce = nonce(pc)
        send(pc, nonce, mapOf("kind" to "text", "mac" to sign(key(pc), "give:$nonce:text:$text")), body.size.toLong()) {
            it.write(body)
        }
    }

    /** `along` is told how much went, from 0 to 100. */
    fun file(pc: Pc, uri: Uri, along: (Int) -> Unit) {
        val name = name(uri)
        val said = size(uri)
        if (said != null) {
            try {
                return file(pc, name, said, along) { open(uri) }
            } catch (_: WrongSize) {
                // Some apps say a size that isn't true.
            }
        }
        val copy = File.createTempFile("give", null, context.cacheDir)
        try {
            open(uri).use { from -> copy.outputStream().use { from.copyTo(it) } }
            file(pc, name, copy.length(), along) { copy.inputStream() }
        } finally {
            copy.delete()
        }
    }

    private class WrongSize : IOException()

    private fun file(pc: Pc, name: String, size: Long, along: (Int) -> Unit, open: () -> InputStream) {
        val nonce = nonce(pc)
        val mac = sign(key(pc), "give:$nonce:file:$size:$name")
        send(pc, nonce, mapOf("kind" to "file", "name" to name, "size" to "$size", "mac" to mac), size) { to ->
            open().use { from ->
                val buffer = ByteArray(64 * 1024)
                var gone = 0L
                while (true) {
                    val n = from.read(buffer)
                    if (n < 0) break
                    gone += n
                    if (gone > size) throw WrongSize()
                    to.write(buffer, 0, n)
                    along(if (size > 0) (gone * 100 / size).toInt() else 100)
                }
                if (gone != size) throw WrongSize()
            }
        }
    }

    private fun key(pc: Pc) = pc.key ?: throw Refused("stranger")

    private fun nonce(pc: Pc): String {
        val body = JSONObject().put("device", me).toString().toByteArray()
        val to = connect("${pc.origin}/give")
        try {
            to.doOutput = true
            to.setRequestProperty("Content-Type", "application/json")
            to.setFixedLengthStreamingMode(body.size)
            to.outputStream.use { it.write(body) }
            return JSONObject(answer(to)).getString("nonce")
        } catch (e: JSONException) {
            throw IOException(e)
        } finally {
            to.disconnect()
        }
    }

    private fun send(pc: Pc, nonce: String, about: Map<String, String>, size: Long, write: (java.io.OutputStream) -> Unit) {
        val query = about.entries.joinToString("&") { "${it.key}=${URLEncoder.encode(it.value, "UTF-8")}" }
        val to = connect("${pc.origin}/give/$nonce?$query")
        try {
            to.doOutput = true
            to.setRequestProperty("Content-Type", "application/octet-stream")
            to.setFixedLengthStreamingMode(size)
            try {
                to.outputStream.use(write)
            } catch (e: WrongSize) {
                throw e
            } catch (e: IOException) {
                // The PC may have said why before hanging up.
                try {
                    answer(to)
                } catch (why: Refused) {
                    throw why
                } catch (_: IOException) {
                    throw e
                }
            }
            answer(to)
        } finally {
            to.disconnect()
        }
    }

    private fun connect(url: String) = (URL(url).openConnection() as HttpURLConnection).apply {
        connectTimeout = 4000
        // The PC answers a file only when it has written it all.
        readTimeout = 60_000
        useCaches = false
    }

    private fun answer(from: HttpURLConnection): String {
        if (from.responseCode == 200) return from.inputStream.use { String(it.upTo(ROOM)) }
        val text = from.errorStream?.use { String(it.upTo(ROOM)) }.orEmpty()
        val why = try {
            JSONObject(text).optString("error")
        } catch (_: JSONException) {
            ""
        }
        throw Refused(why)
    }

    private fun InputStream.upTo(most: Int): ByteArray {
        val all = java.io.ByteArrayOutputStream()
        val buffer = ByteArray(4096)
        while (all.size() < most) {
            val n = read(buffer)
            if (n < 0) break
            all.write(buffer, 0, n)
        }
        return all.toByteArray()
    }

    private fun open(uri: Uri): InputStream =
        context.contentResolver.openInputStream(uri) ?: throw IOException("nothing there")

    private fun ask(uri: Uri, column: String): String? = try {
        context.contentResolver.query(uri, arrayOf(column), null, null, null)?.use {
            if (it.moveToFirst() && !it.isNull(0)) it.getString(0) else null
        }
    } catch (_: RuntimeException) {
        // Some apps don't answer, or do it badly.
        null
    }

    private fun size(uri: Uri) = ask(uri, OpenableColumns.SIZE)?.toLongOrNull()?.takeIf { it > 0 }

    private fun name(uri: Uri): String {
        val kind = context.contentResolver.getType(uri)?.let(MimeTypeMap.getSingleton()::getExtensionFromMimeType)
        return named(ask(uri, OpenableColumns.DISPLAY_NAME) ?: uri.lastPathSegment, kind)
    }

    /** A file the PC has for this phone, into Downloads. */
    fun take(origin: String, gift: Gift): Uri {
        val all: ContentResolver = context.contentResolver
        val from = connect("$origin/parcel/${gift.id}")
        try {
            if (from.responseCode != 200) throw IOException("answer ${from.responseCode}")
            val kind = MimeTypeMap.getSingleton().getMimeTypeFromExtension(gift.name.substringAfterLast('.', "").lowercase())
            val place = all.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, gift.name)
                put(MediaStore.MediaColumns.MIME_TYPE, kind ?: "application/octet-stream")
                put(MediaStore.MediaColumns.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/Nexus")
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }) ?: throw IOException("no place")
            try {
                val size = from.inputStream.use { it ->
                    (all.openOutputStream(place) ?: throw IOException("no place")).use { to -> it.copyTo(to) }
                }
                if (from.contentLengthLong != size) throw IOException("only a part")
                all.update(place, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
                return place
            } catch (e: Exception) {
                all.delete(place, null, null)
                throw e
            }
        } finally {
            from.disconnect()
        }
    }

    companion object {
        const val TEXT_MOST = 64 * 1024
        private const val ROOM = 16 * 1024

        /** A name for the PC, with its extension: without it Windows wouldn't know what it is. */
        fun named(name: String?, kind: String?): String {
            val plain = name?.substringAfterLast('/')?.trim().orEmpty().ifEmpty { "file" }.take(150)
            return if (kind == null || plain.substringAfterLast('.', "").length in 1..12) plain else "$plain.$kind"
        }
    }
}

/** Something from the PC. For a file `text` is empty; for the others `name` is. */
data class Gift(val id: String, val kind: String, val text: String, val name: String) {
    companion object {
        private val ID = Regex("[0-9a-f]{32}")

        fun read(json: String): Gift? = try {
            val from = JSONObject(json)
            val gift = Gift(from.optString("id"), from.optString("kind"), from.optString("text"), Give.named(from.optString("name"), null))
            gift.takeIf {
                ID.matches(it.id) && when (it.kind) {
                    "file" -> true
                    "text" -> it.text.isNotEmpty()
                    // Nothing that could start something else on the phone.
                    "link" -> it.text.startsWith("https://", true) || it.text.startsWith("http://", true)
                    else -> false
                }
            }
        } catch (_: JSONException) {
            null
        }
    }
}
