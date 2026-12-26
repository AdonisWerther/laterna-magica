package de.spektrafilm.studio

import de.spektrafilm.studio.ui.i18n.AppLanguage
import de.spektrafilm.studio.ui.i18n.StudioI18n
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class StudioI18nTest {

    @Test
    fun normalizeLocaleTagMapsFiveLanguagesAndFallsBackToEnglish() {
        assertEquals("de", StudioI18n.normalizeLocaleTag("de-DE"))
        assertEquals("de", StudioI18n.normalizeLocaleTag("de_AT"))
        assertEquals("en", StudioI18n.normalizeLocaleTag("en-GB"))
        assertEquals("fr", StudioI18n.normalizeLocaleTag("fr-CA"))
        assertEquals("es", StudioI18n.normalizeLocaleTag("es-419"))
        assertEquals("it", StudioI18n.normalizeLocaleTag("it_CH"))
        assertEquals("en", StudioI18n.normalizeLocaleTag("ja-JP"))
        assertEquals("en", StudioI18n.normalizeLocaleTag("zh_CN.UTF-8"))
        assertEquals("en", StudioI18n.normalizeLocaleTag("pt-BR"))
        assertEquals("en", StudioI18n.normalizeLocaleTag("C.UTF-8"))
        assertEquals("en", StudioI18n.normalizeLocaleTag(""))
    }

    @Test
    fun formatTemplateSubstitutesNamedPlaceholders() {
        val out = StudioI18n.formatTemplate(
            "Loaded {name} ({w}×{h} px)",
            "name" to "IMG_01.JPG",
            "w" to "4000",
            "h" to "3000"
        )
        assertEquals("Loaded IMG_01.JPG (4000×3000 px)", out)
    }

    @Test
    fun appLanguageFromCodeDefaultsToAuto() {
        assertEquals(AppLanguage.AUTO, AppLanguage.fromCode(null))
        assertEquals(AppLanguage.AUTO, AppLanguage.fromCode("unknown"))
        assertEquals(AppLanguage.FR, AppLanguage.fromCode("fr"))
        assertEquals(AppLanguage.IT, AppLanguage.fromCode("it"))
    }

    @Test
    fun loadFromProviderDoesNotLatchLoadedOnFailureAndRecoversOnRetry() {
        StudioI18n.resetForTest()
        assertFalse(StudioI18n.isLoaded())

        // Failing provider must NOT latch loaded=true
        StudioI18n.loadFromProvider { code -> error("missing asset $code") }
        assertFalse(StudioI18n.isLoaded())
        assertEquals("tab.film", StudioI18n.tr("en", "tab.film"))

        // Subsequent valid load succeeds and latches loaded=true
        StudioI18n.loadFromProvider { code ->
            when (code) {
                "en" -> """{"tab.film":"Film"}"""
                "fr" -> """{"tab.film":"Pellicule"}"""
                else -> error("unavailable")
            }
        }
        assertTrue(StudioI18n.isLoaded())
        assertEquals("Pellicule", StudioI18n.tr("fr", "tab.film"))
        assertEquals("Film", StudioI18n.tr("de", "tab.film"))
        StudioI18n.resetForTest()
    }
}
