package io.github.saviartache.nightingale

import android.app.Application
import android.content.Context
import android.net.Uri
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
    private val notices = Channel<String>(8, BufferOverflow.DROP_OLDEST)
    private val state = MutableStateFlow(Catalog())
    private val player = MutableStateFlow(Playback())
    val messages = notices.receiveAsFlow()
    val catalog = state.asStateFlow()
    val playback = player.asStateFlow()

    @Volatile private var ready = false

    fun notice(message: String) {
        notices.trySend(message)
    }

    fun start(app: Application) {
        scope.launch {
            try {
                if (!Native.start(app, app.filesDir.absolutePath)) {
                    failed("Не удалось открыть хранилище Nightingale")
                    return@launch
                }
                ready = true
                while (true) {
                    val event = Native.receive() ?: break
                    try {
                        accept(JSONObject(event))
                    } catch (_: JSONException) {
                        notices.trySend("Плеер вернул некорректные данные")
                    }
                }
                failed("Служба Nightingale остановлена")
            } catch (_: LinkageError) {
                failed("Не удалось загрузить библиотеку Nightingale")
            } catch (_: RuntimeException) {
                failed("Не удалось запустить плеер")
            }
        }
    }

    private fun failed(reason: String) {
        ready = false
        state.value = state.value.copy(busy = false)
        player.value = Playback()
        notices.trySend(reason)
    }

    private fun accept(data: JSONObject) {
        when (val type = data.getString("type")) {
            "playback" -> player.value = data.playback()
            "position" -> player.value = player.value.copy(position = data.getLong("position"))
            "message" -> notices.trySend(data.getString("message"))
            else -> state.value = state.value.applyEvent(type, data)
        }
    }

    fun send(action: String, value: String = "", number: Long = 0L) {
        if (!ready) {
            notices.trySend("Плеер ещё не готов")
        } else if (!Native.send(action, value, number)) {
            notices.trySend("Не удалось выполнить команду, повторите действие")
        }
    }

    fun cover(key: String): ByteArray? = if (ready) Native.cover(key) else null

    fun import(app: Context, uris: List<Uri>) {
        scope.launch {
            for (uri in uris) {
                val success = importAudio(app, uri) { name -> ready && Native.send("import", name, 0) }
                if (!success) notices.trySend("Не удалось импортировать аудиофайл")
            }
        }
    }
}
