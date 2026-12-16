package io.github.saviartache.nightingale.playback

import android.content.ComponentName
import android.widget.Toast
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import io.github.saviartache.nightingale.Bridge
import java.util.concurrent.ExecutionException

@Composable
internal fun ConnectPlayback() {
    val context = LocalContext.current.applicationContext
    LifecycleStartEffect(context) {
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val binding = MediaController.Builder(context, token).buildAsync()
        var visible = true
        binding.addListener({
            if (visible && !binding.isCancelled) {
                try {
                    binding.get()
                } catch (_: ExecutionException) {
                    Toast.makeText(context, Bridge.language.value.noPlayback, Toast.LENGTH_LONG).show()
                } catch (_: InterruptedException) {
                    Thread.currentThread().interrupt()
                }
            }
        }, ContextCompat.getMainExecutor(context))
        onStopOrDispose {
            visible = false
            MediaController.releaseFuture(binding)
        }
    }
}
