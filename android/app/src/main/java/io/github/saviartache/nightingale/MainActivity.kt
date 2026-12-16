package io.github.saviartache.nightingale

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.OpenMultipleDocuments
import androidx.activity.viewModels
import io.github.saviartache.nightingale.playback.ConnectPlayback
import io.github.saviartache.nightingale.ui.Nightingale
import io.github.saviartache.nightingale.ui.Search

class MainActivity : ComponentActivity() {
    internal val search by viewModels<Search>()
    private val files = registerForActivityResult(OpenMultipleDocuments()) { uris ->
        if (uris.isNotEmpty()) Bridge.import(applicationContext, uris)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            ConnectPlayback()
            Nightingale(search) { files.launch(arrayOf("audio/*", "application/ogg")) }
        }
    }
}
