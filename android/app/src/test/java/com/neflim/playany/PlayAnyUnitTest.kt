package com.neflim.playany

import com.neflim.playany.data.CanvasVideoIndex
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

    @Test
    fun strictAudioFilterRejectsVideosAndRandomFormats() {
        assertTrue(LibraryScanner.isAllowedAudioFormat("song.opus", "audio/ogg"))
        assertTrue(LibraryScanner.isAllowedAudioFormat("album.flac", "audio/flac"))
        assertTrue(LibraryScanner.isAllowedAudioFormat("track.m4a", "audio/mp4"))
        assertTrue(LibraryScanner.isAllowedAudioFormat("song.mp3", "audio/mpeg"))

        assertFalse(LibraryScanner.isAllowedAudioFormat("clip.webm", "video/webm"))
        assertFalse(LibraryScanner.isAllowedAudioFormat("clip.webm", "audio/webm"))
        assertFalse(LibraryScanner.isAllowedAudioFormat("video.mp4", "video/mp4"))
        assertFalse(LibraryScanner.isAllowedAudioFormat("voice.amr", "audio/amr"))
        assertFalse(LibraryScanner.isAllowedAudioFormat("voice.3gp", "audio/3gpp"))
    }

    @Test
    fun excludesWhatsappVoiceNotesAndSystemAudio() {
        assertTrue(
            LibraryScanner.isJunkAudioOrFolder(
                "Android/media/com.whatsapp/WhatsApp/Media/WhatsApp Voice Notes/",
                "PTT-20261216-WA0003.opus",
            )
        )
        assertTrue(LibraryScanner.isJunkAudioOrFolder("Download/", "PTT-20261216-WA0001.opus"))
        assertTrue(LibraryScanner.isJunkAudioOrFolder("Recordings/Call/", "call_123.m4a"))
        assertTrue(LibraryScanner.isJunkAudioOrFolder("Ringtones/", "tone.ogg"))

        assertFalse(LibraryScanner.isJunkAudioOrFolder("Music/Lana Del Rey/", "West Coast.opus"))
        assertFalse(LibraryScanner.isJunkAudioOrFolder("Download/Musica/", "Instant Crush.flac"))
    }

    @Test
    fun folderMatchingRespectsSelectedFoldersAndSubfoldersFlag() {
        val selected = listOf("Music/")
        assertTrue(LibraryScanner.matchesSelectedFolders("Music/", selected, includeSubfolders = true))
        assertTrue(LibraryScanner.matchesSelectedFolders("Music/FLAC/Discovery/", selected, includeSubfolders = true))
        assertFalse(LibraryScanner.matchesSelectedFolders("Download/", selected, includeSubfolders = true))

        assertTrue(LibraryScanner.matchesSelectedFolders("Music/", selected, includeSubfolders = false))
        assertFalse(LibraryScanner.matchesSelectedFolders("Music/FLAC/", selected, includeSubfolders = false))
    }
}

class CanvasVideoIndexTest {
    private val index = CanvasVideoIndex(
        listOf(
            "Lana Del Rey - West Coast [oKxuiw3iMBE].webm" to "webm",
            "Lana Del Rey - West Coast [oKxuiw3iMBE].mp4" to "mp4",
            "Otro Artista - Otro Tema.canvas.mp4" to "otro",
            "portada.jpg" to "imagen",
            "Loop.gif" to "gif",
        )
    )

    @Test
    fun matchesByYoutubeIdEvenIfTheNameChanged() {
        assertEquals("mp4", index.match("cualquier nombre [oKxuiw3iMBE]", "x", "y"))
    }

    @Test
    fun matchesByFileNameOrArtistAndTitle() {
        assertEquals("mp4", index.match("Lana Del Rey - West Coast", "", ""))
        assertEquals("otro", index.match("01 pista", "Otro Artista", "Otro Tema"))
        assertEquals("gif", index.match("loop", "", ""))
    }

    @Test
    fun ignoresImagesAndSongsWithoutVideo() {
        assertEquals(null, index.match("portada", "", ""))
        assertEquals(null, index.match("Tema sin video [aaaaaaaaaaa]", "Alguien", "Tema sin video"))
    }
}
