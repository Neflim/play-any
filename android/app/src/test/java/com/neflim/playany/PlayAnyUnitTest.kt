package com.neflim.playany

import com.neflim.playany.data.LibraryScanner
import com.neflim.playany.data.UpdateChecker
import com.neflim.playany.model.AndroidPalette
import com.neflim.playany.model.AndroidUiLayout
import com.neflim.playany.model.formatDuration
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayAnyUnitTest {

    @Test
    fun codecDetectionHandlesOpusAndFlac() {
        assertEquals("OPUS", LibraryScanner.detectCodec("opus", "audio/ogg"))
        assertEquals("OPUS", LibraryScanner.detectCodec("", "audio/opus"))
        assertEquals("FLAC", LibraryScanner.detectCodec("flac", "audio/flac"))
        assertEquals("M4A", LibraryScanner.detectCodec("m4a", "audio/mp4"))
    }

    @Test
    fun normalizesYoutubeDownloadAnyFilenamesAndTopicSuffix() {
        val (title, artist) = LibraryScanner.normalizeTitleAndArtist(
            rawTitle = "",
            rawArtist = "<unknown>",
            displayName = "Lana Del Rey - Topic - West Coast [oKxuiw3iMBE].opus",
        )
        assertEquals("Lana Del Rey", artist)
        assertTrue(title.contains("West Coast"))
        assertFalse(title.contains("oKxuiw3iMBE"))
    }

    @Test
    fun semverComparisonWorksForAndroidReleases() {
        assertTrue(UpdateChecker.isNewerVersion("0.6.0", "0.6.1"))
        assertTrue(UpdateChecker.isNewerVersion("0.6.0", "v1.0.0"))
        assertFalse(UpdateChecker.isNewerVersion("0.6.0", "0.6.0"))
        assertFalse(UpdateChecker.isNewerVersion("0.6.1", "0.6.0"))
    }

    @Test
    fun layoutsPalettesAndDurationFormatAreValid() {
        assertEquals(AndroidUiLayout.VINYL_RETRO, AndroidUiLayout.fromId("vinyl-retro"))
        assertEquals(AndroidPalette.ADAPTIVE, AndroidPalette.fromId("adaptive"))
        assertEquals("3:05", formatDuration(185_000L))
    }
}
