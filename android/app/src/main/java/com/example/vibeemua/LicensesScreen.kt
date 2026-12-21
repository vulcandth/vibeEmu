package com.example.vibeemua

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import com.mikepenz.aboutlibraries.ui.compose.android.produceLibraries
import com.mikepenz.aboutlibraries.ui.compose.m3.LibrariesContainer

@Composable
internal fun LicensesScreen(back: () -> Unit) {
    val libraries by produceLibraries(R.raw.aboutlibraries)
    Page("Android libraries", back) {
        LibrariesContainer(libraries = libraries, modifier = Modifier.fillMaxSize())
    }
}
