package de.spektrafilm.studio

import de.spektrafilm.studio.data.ReferenceMatchParser
import de.spektrafilm.studio.data.ReferenceTransferControlsDto
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReferenceMatchParserTest {

    @Test
    fun parsesValidFfiReportAndSerializesControls() {
        val sampleJson = """
            {
              "ok": true,
              "data": {
                "elapsed_ms": 182,
                "signature": {
                  "reference_name": "reala_100_vintage.jpg",
                  "source_width": 1600,
                  "source_height": 1067,
                  "color": {
                    "is_monochrome": false,
                    "luma_quantiles": [0.07, 0.14, 0.26, 0.38, 0.50, 0.62, 0.75, 0.87, 0.95]
                  },
                  "sharpness": {
                    "sharpness_score": 0.48
                  },
                  "grain": {
                    "grain_rms_luma": 0.026
                  },
                  "halation": {
                    "halation_detected": true
                  }
                },
                "candidates": [
                  {
                    "rank": 1,
                    "film_id": "fujifilm_reala_100",
                    "film_name": "Fujicolor Reala 100",
                    "print_profile": "fujifilm_crystal_archive_typeii",
                    "print_name": "Fujifilm Crystal Archive Type II",
                    "scan_film": false,
                    "score_pct": 92.4,
                    "is_bw": false,
                    "is_positive": false
                  },
                  {
                    "rank": 2,
                    "film_id": "kodak_portra_160",
                    "film_name": "Kodak Portra 160",
                    "print_profile": "kodak_portra_endura",
                    "print_name": "Kodak Portra Endura",
                    "scan_film": false,
                    "score_pct": 87.1,
                    "is_bw": false,
                    "is_positive": false
                  },
                  {
                    "rank": 3,
                    "film_id": "fujifilm_provia_100f",
                    "film_name": "Fujichrome Provia 100F",
                    "print_profile": null,
                    "print_name": null,
                    "scan_film": true,
                    "score_pct": 81.5,
                    "is_bw": false,
                    "is_positive": true
                  }
                ]
              }
            }
        """.trimIndent()

        val report = ReferenceMatchParser.parseReport(sampleJson).getOrThrow()
        assertEquals("reala_100_vintage.jpg", report.signature.referenceName)
        assertFalse(report.signature.isMonochrome)
        assertTrue(report.signature.halationDetected)
        assertEquals(3, report.candidates.size)
        assertEquals("fujifilm_reala_100", report.candidates[0].filmId)
        assertFalse(report.candidates[0].scanFilm)
        assertTrue(report.candidates[2].scanFilm)
        assertEquals(null, report.candidates[2].printProfile)

        val ctrlJson = JSONObject(ReferenceTransferControlsDto(colorFidelity = 0.6f).toJson())
        assertEquals(0.6, ctrlJson.getDouble("color_fidelity"), 1e-4)
        assertTrue(ctrlJson.getBoolean("apply_softness"))
    }
}
