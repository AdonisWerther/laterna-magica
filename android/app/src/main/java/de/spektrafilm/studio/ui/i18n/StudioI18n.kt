package de.spektrafilm.studio.ui.i18n

import android.content.Context
import android.os.LocaleList
import android.util.Log
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import org.json.JSONObject
import java.util.Locale

enum class AppLanguage(val code: String, val autonym: String) {
    AUTO("auto", "Auto"),
    DE("de", "Deutsch"),
    EN("en", "English"),
    FR("fr", "Français"),
    ES("es", "Español"),
    IT("it", "Italiano");

    companion object {
        val EXPLICIT = listOf(DE, EN, FR, ES, IT)

        fun fromCode(code: String?): AppLanguage =
            entries.firstOrNull { it.code.equals(code?.trim(), ignoreCase = true) } ?: AUTO
    }
}

val LocalAppLang = staticCompositionLocalOf { "en" }

object StudioI18n {
    private const val TAG = "StudioI18n"
    private val supported = setOf("de", "en", "fr", "es", "it")

    @Volatile
    private var catalogs: Map<String, Map<String, String>> = emptyMap()

    @Volatile
    private var loaded: Boolean = false

    fun isLoaded(): Boolean = loaded

    internal fun resetForTest() {
        synchronized(this) {
            catalogs = emptyMap()
            loaded = false
        }
    }

    fun init(context: Context) {
        loadFromProvider { code ->
            context.assets.open("spektrafilm_data/i18n/$code.json")
                .bufferedReader(Charsets.UTF_8)
                .use { it.readText() }
        }
    }

    internal fun loadFromProvider(reader: (String) -> String) {
        if (loaded) return
        synchronized(this) {
            if (loaded) return
            val map = mutableMapOf<String, Map<String, String>>()
            for (code in supported) {
                runCatching {
                    val raw = reader(code)
                    val obj = JSONObject(raw)
                    val inner = HashMap<String, String>(obj.length())
                    val keys = obj.keys()
                    while (keys.hasNext()) {
                        val k = keys.next()
                        inner[k] = obj.optString(k, k)
                    }
                    if (inner.isNotEmpty()) {
                        map[code] = inner
                    }
                }.onFailure { err ->
                    runCatching { Log.e(TAG, "Failed to load i18n catalog '$code'", err) }
                }
            }
            if (map.isNotEmpty()) {
                catalogs = map
            }
            if (map["en"]?.isNotEmpty() == true) {
                loaded = true
            }
        }
    }

    fun normalizeLocaleTag(tag: String?): String {
        val trimmed = tag?.trim().orEmpty()
        if (trimmed.isEmpty()) return "en"
        val primary = trimmed.split('-', '_', '.', '@', ' ').firstOrNull()?.lowercase(Locale.ROOT).orEmpty()
        return if (primary in supported) primary else "en"
    }

    fun detectOsLanguage(): String {
        val tag = runCatching {
            val list = LocaleList.getDefault()
            if (list.size() > 0) list[0].toLanguageTag() else Locale.getDefault().toLanguageTag()
        }.getOrElse {
            Locale.getDefault().language
        }
        return normalizeLocaleTag(tag)
    }

    fun resolve(pref: AppLanguage): String =
        if (pref == AppLanguage.AUTO) detectOsLanguage() else pref.code

    fun tr(lang: String, key: String): String {
        catalogs[lang]?.get(key)?.let { return it }
        catalogs["en"]?.get(key)?.let { return it }
        return key
    }

    fun formatTemplate(template: String, vararg args: Pair<String, String>): String {
        var out = template
        for ((name, value) in args) {
            out = out.replace("{$name}", value)
        }
        return out
    }

    fun trFmt(lang: String, key: String, vararg args: Pair<String, String>): String =
        formatTemplate(tr(lang, key), *args)

    fun trCatalog(lang: String, key: String, fallback: String): String {
        catalogs[lang]?.get(key)?.let { return it }
        catalogs["en"]?.get(key)?.let { return it }
        return fallback
    }
}

@Composable
fun tr(key: String): String = StudioI18n.tr(LocalAppLang.current, key)

@Composable
fun trFmt(key: String, vararg args: Pair<String, String>): String =
    StudioI18n.trFmt(LocalAppLang.current, key, *args)

@Composable
fun trCatalog(key: String, fallback: String): String =
    StudioI18n.trCatalog(LocalAppLang.current, key, fallback)
