package io.github.saviartache.nightingale

import android.app.Application
import android.content.Context
import android.content.SharedPreferences
import android.net.Uri
import androidx.core.content.edit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.launch
import org.json.JSONException
import org.json.JSONObject

class NightingaleApp : Application() {
    override fun onCreate() {
        super.onCreate()
        Bridge.start(this)
    }
}

private object Native {
    init { System.loadLibrary("nightingale_android") }
    external fun start(context: Context, root: String): Boolean
    external fun send(action: String, value: String, number: Long): Boolean
    external fun receive(): String?
    external fun cover(key: String): ByteArray?
}

internal object Bridge {
    // Both the activity and the playback service can outlive each other.
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val notices = Channel<LocalizedMessage>(8, BufferOverflow.DROP_OLDEST)
    private lateinit var appearance: SharedPreferences
    private val locale = MutableStateFlow(Language.Ru)
    private val state = MutableStateFlow(Catalog())
    private val player = MutableStateFlow(Playback())
    val messages = notices.receiveAsFlow()
    val catalog = state.asStateFlow()
    val playback = player.asStateFlow()
    val language = locale.asStateFlow()

    @Volatile private var ready = false

    fun notice(message: LocalizedMessage) {
        notices.trySend(message)
    }

    fun setLanguage(value: Language) {
        if (locale.value == value) return
        appearance.edit { putString("language", value.code) }
        locale.value = value
    }

    fun start(app: Application) {
        appearance = app.getSharedPreferences("appearance", Context.MODE_PRIVATE)
        locale.value = Language.from(appearance.getString("language", null))
        scope.launch {
            try {
                if (!Native.start(app, app.filesDir.absolutePath)) {
                    failed("Не удалось открыть хранилище Nightingale", "Couldn’t open Nightingale storage")
                    return@launch
                }
                ready = true
                while (true) {
                    val event = Native.receive() ?: break
                    try {
                        accept(JSONObject(event))
                    } catch (_: JSONException) {
                        notice(LocalizedMessage("Плеер вернул некорректные данные", "Invalid player response"))
                    }
                }
                failed("Служба Nightingale остановлена", "The Nightingale service has stopped")
            } catch (_: LinkageError) {
                failed("Не удалось загрузить библиотеку Nightingale", "Couldn’t load the Nightingale library")
            } catch (_: RuntimeException) {
                failed("Не удалось запустить плеер", "Couldn’t start the player")
            }
        }
    }

    private fun failed(ru: String, en: String) {
        ready = false
        state.value = state.value.copy(busy = false)
        player.value = Playback()
        notice(LocalizedMessage(ru, en))
    }

    private fun accept(data: JSONObject) {
        when (val type = data.getString("type")) {
            "playback" -> player.value = data.playback()
            "position" -> player.value = player.value.copy(position = data.getLong("position"))
            "message" -> notice(LocalizedMessage(data.getString("message"), data.getString("messageEn")))
            else -> state.value = state.value.applyEvent(type, data)
        }
    }

    fun send(action: String, value: String = "", number: Long = 0L) {
        if (!ready) {
            notice(LocalizedMessage("Плеер ещё не готов", "The player isn’t ready yet"))
        } else if (!Native.send(action, value, number)) {
            notice(LocalizedMessage("Не удалось выполнить команду, повторите действие", "Command failed. Try again."))
        }
    }

    fun cover(key: String): ByteArray? = if (ready) Native.cover(key) else null

    fun import(app: Context, uris: List<Uri>) {
        scope.launch {
            for (uri in uris) {
                val success = importAudio(app, uri) { name -> ready && Native.send("import", name, 0) }
                if (!success) notice(LocalizedMessage("Не удалось импортировать аудиофайл", "Couldn’t import the audio file"))
            }
        }
    }
}
