package deck.nexus

import org.json.JSONArray
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PcTest {
    private val nonce = "1".repeat(32)
    private val key = "2".repeat(32)
    private val reply = """{"nexus":2,"id":"0123456789abcdef","name":"FISSO","port":8100,"mac":"02:00:5e:10:ff:01"}"""
    private fun read(text: String, ip: String = "192.168.1.5", known: List<Pc> = emptyList()) =
        Seen.read(text, ip, nonce, known)
    private val pc = read(reply)!!.pc
    private val mine = pc.copy(key = key)

    /** The signed answer of the real PC, which says it's at `ip`. */
    private fun signed(ip: String) = reply.replace(
        "\"nexus\":2",
        "\"nexus\":2,\"proof\":\"${sign(key, "here:$nonce:${pc.id}:$ip:8100:${pc.mac}:0")}\"",
    )

    @Test
    fun `reads the answer of a PC and discards the others`() {
        assertEquals("http://192.168.1.5:8100", pc.origin)
        for (bad in listOf("", "ciao", "{}", "[]", reply.replace("8100", "0"), reply.replace("0123", "../x"), reply.replace(":2,", ":1,")))
            assertNull(bad, read(bad))
        assertEquals(0, pc.app)
        assertEquals(7, read(reply.replace("\"nexus\":2", "\"nexus\":2,\"app\":7"))!!.pc.app)
        assertNull(read(reply.replace("\"02:00:5e:10:ff:01\"", "null"))!!.pc.mac)
    }

    @Test
    fun `an address written by hand is one of the home network`() {
        assertEquals("192.168.1.20" to 8100, placeOf(" 192.168.1.20 ", 8100))
        assertEquals("10.0.0.7" to 8200, placeOf("http://10.0.0.7:8200/", 8100))
        for (bad in listOf("", "pc", "8.8.8.8", "192.168.1", "192.168.1.300", "192.168.1.2:0", "1:2:3")) assertNull(bad, placeOf(bad, 8100))
    }

    @Test
    fun `the signature is the standard one`() {
        // RFC 4231, case 2: the same test is in the engine and in the interface.
        assertEquals(
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
            sign("Jefe", "what do ya want for nothing?"),
        )
    }

    @Test
    fun `a fake PC does not take the place of the real one`() {
        val known = listOf(mine)
        val moved = read(signed("192.168.1.9"), "192.168.1.9", known)!!
        assertTrue(moved.sure && moved.answersFor(mine))
        assertEquals(listOf(mine.copy(ip = "192.168.1.9")), known.updated(moved))
        // Without a signature, or with one taken from the real PC and sent from another address.
        for (text in listOf(reply, signed("192.168.1.5"))) {
            val fake = read(text, "192.168.1.66", known)!!
            assertFalse(fake.sure || fake.answersFor(mine))
            assertEquals(known, known.updated(fake))
        }
        // From the same address, forgotten: it's on, but nothing of what is known changes.
        val forgot = read(reply.replace("FISSO", "ALTRO"), known = known)!!
        assertTrue(!forgot.sure && forgot.answersFor(mine))
        assertEquals(known, known.updated(forgot))
    }

    @Test
    fun `saved PCs come back the same`() {
        val other = pc.copy(id = "fedcba9876543210", mac = null, app = 4)
        val saved = JSONArray(listOf(mine, other).map(Pc::toJson)).toString()
        assertEquals(listOf(mine, other), Pc.list(saved))
        assertEquals(emptyList<Pc>(), Pc.list("rotto"))
        assertEquals(emptyList<Pc>(), Pc.list(null))
    }

    @Test
    fun `a new address is updated, the network card is not lost`() {
        val moved = listOf(pc).updated(Seen(pc.copy(ip = "192.168.1.9", mac = null), false))
        assertEquals(listOf(pc.copy(ip = "192.168.1.9")), moved)
    }

    @Test
    fun `the wake signal`() {
        val packet = wakePacket("02:00:5e:10:ff:01")!!
        val mac = byteArrayOf(2, 0, 0x5e, 0x10, -1, 1)
        assertEquals(102, packet.size)
        assertArrayEquals(ByteArray(6) { -1 }, packet.copyOf(6))
        for (i in 1..16) assertArrayEquals(mac, packet.copyOfRange(i * 6, i * 6 + 6))
        for (bad in listOf("", "02:00", "zz:00:5e:10:ff:01", "2:0:5e:10:ff:1")) assertNull(wakePacket(bad))
    }

    @Test
    fun `the address that reaches the whole network`() {
        val ip = byteArrayOf(192.toByte(), 168.toByte(), 50, 7)
        assertArrayEquals(byteArrayOf(192.toByte(), 168.toByte(), 50, -1), broadcast(ip, 24))
        assertArrayEquals(byteArrayOf(192.toByte(), 168.toByte(), 51, -1), broadcast(ip, 23))
        assertArrayEquals(byteArrayOf(192.toByte(), 168.toByte(), 50, 15), broadcast(ip, 28))
    }

    @Test
    fun `what the PC gives is checked`() {
        val id = "0a".repeat(16)
        fun read(kind: String, text: String) = Gift.read("""{"id":"$id","kind":"$kind","text":"$text"}""")
        assertEquals("ciao", read("text", "ciao")?.text)
        assertEquals("https://example.com", read("link", "https://example.com")?.text)
        assertNull(read("link", "intent://x"))
        assertNull(read("other", "x"))
        assertNull(Gift.read("""{"id":"../a","kind":"file","name":"a.txt"}"""))
        assertEquals("b.txt", Gift.read("""{"id":"$id","kind":"file","name":"../b.txt"}""")?.name)
    }

    @Test
    fun `files keep a name Windows understands`() {
        assertEquals("a.jpg", Give.named("a.jpg", "png"))
        assertEquals("1000012.png", Give.named("image/1000012", "png"))
        assertEquals("file.pdf", Give.named(null, "pdf"))
        assertEquals("notes", Give.named("notes", null))
    }
}
