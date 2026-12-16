package io.github.saviartache.nightingale

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.OpenMultipleDocuments
import io.github.saviartache.nightingale.playback.ConnectPlayback
import io.github.saviartache.nightingale.ui.Nightingale

class MainActivity : ComponentActivity() {
    private val files = registerForActivityResult(OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) Bridge.import(applicationContext, uris)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            ConnectPlayback()
            Nightingale { files.launch(arrayOf("audio/*", "application/ogg")) }
        }
    }
}
