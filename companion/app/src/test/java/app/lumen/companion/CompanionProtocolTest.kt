package app.lumen.companion

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class CompanionProtocolTest {

    @Test
    fun formatsAndVerifiesPairCodes() {
        assertEquals("482917", PairingStore.normalizeCode("482 917"))
        assertEquals("482 917", PairingStore.formatPairCode("482917"))
        assertTrue(PairingStore.constantTimeEquals("abc123", "abc123"))
        assertFalse(PairingStore.constantTimeEquals("abc123", "abc124"))
        assertFalse(PairingStore.constantTimeEquals("abc", "abcd"))
        assertEquals(64, PairingStore.qrPairHash("482 917").length)
        assertEquals(PairingStore.qrPairHash("482917"), PairingStore.qrPairHash("482 917"))
    }

    @Test
    fun parsesQrPairingPayloads() {
        val payload = QrPairing.parsePayload(
            "lumen://pair?v=1&h=192.168.1.10,10.0.0.5&p=18767&c=482917&n=My%20PC",
        )
        assertNotNull(payload)
        assertEquals(listOf("192.168.1.10", "10.0.0.5"), payload!!.hosts)
        assertEquals(18767, payload.port)
        assertEquals("482917", payload.code)
        assertEquals("My PC", payload.pcName)

        assertNull(QrPairing.parsePayload("https://example.com"))
        assertNull(QrPairing.parsePayload("lumen://pair?v=1&h=192.168.1.10&p=18767&c=123"))
        assertNull(QrPairing.parsePayload("lumen://pair?v=1&h=&p=18767&c=482917"))
    }

    @Test
    fun parsesHttpPathAndQueryParameters() {
        val parsed = CompanionHttpServer.parseTarget("/api/upload?name=photo%201.jpg&mime=image%2Fjpeg")
        assertEquals("/api/upload", parsed.path)
        assertEquals("photo 1.jpg", parsed.query["name"])
        assertEquals("image/jpeg", parsed.query["mime"])
    }

    @Test
    fun sanitizesUploadedFilenames() {
        assertEquals("test_file.jpg", MediaProvider.sanitizeFilename("../../test:file.jpg"))
        assertTrue(MediaProvider.sanitizeFilename("..").endsWith(".bin"))
    }

    @Test
    fun parsesHttpByteRanges() {
        assertNull(CompanionHttpServer.parseByteRange(null, 1000L))
        assertEquals(0L..999L, CompanionHttpServer.parseByteRange("bytes=0-", 1000L))
        assertEquals(0L..1023L, CompanionHttpServer.parseByteRange("bytes=0-1023", 4096L))
        assertEquals(500L..999L, CompanionHttpServer.parseByteRange("bytes=500-999", 1000L))
        assertEquals(744L..999L, CompanionHttpServer.parseByteRange("bytes=-256", 1000L))
        assertNull(CompanionHttpServer.parseByteRange("bytes=1200-1500", 1000L))
        assertNull(CompanionHttpServer.parseByteRange("items=0-10", 1000L))
    }
}
