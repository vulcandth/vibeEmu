package com.example.vibeemua

import java.util.UUID

data class GameInstance(
    val id: String = UUID.randomUUID().toString(),
    val nickname: String,
    val romDisplayName: String,
    val createdAtMillis: Long = System.currentTimeMillis(),
    val lastSavExportMillis: Long? = null,
    val favorite: Boolean = false,
    val lastPlayedMillis: Long? = null,
    val demo: Boolean = false,
    val features: CartridgeFeatures? = null,
)

data class CartridgeFeatures(
    val title: String,
    val color: Boolean,
    val superGameBoy: Boolean,
    val battery: Boolean,
    val clock: Boolean,
    val ramBytes: Int,
)
