package app.lumen.companion

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
