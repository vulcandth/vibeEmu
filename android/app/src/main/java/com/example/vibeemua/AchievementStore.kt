package com.example.vibeemua

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Called serially off the UI and emulation threads. Only persistent sign-ins
 * reach AndroidKeyStore. The caller owns all plaintext buffers. */
internal interface AchievementStore {
    fun exists(): Boolean
    fun load(): ByteArray
    fun save(token: ByteArray)
    fun clear()
}

internal class DeviceAchievementStore(
    noBackupDirectory: File,
    private val alias: String = "vibeEmu.RetroAchievements",
) : AchievementStore {
    private val record = File(noBackupDirectory, "retroachievements.bin")
    private val provider = "AndroidKeyStore"
    private val cipher = "AES/GCM/NoPadding"

    private fun keys() = KeyStore.getInstance(provider).apply { load(null) }

    override fun exists() = record.isFile

    override fun save(token: ByteArray) {
        require(token.size in 3..2049)
        val key = keys().getKey(alias, null) as? SecretKey ?: generateKey()
        val encrypt = Cipher.getInstance(cipher).apply { init(Cipher.ENCRYPT_MODE, key) }
        // Android Keystore generates a fresh IV for every encryption.
        val iv = encrypt.iv
        require(iv.size == 12)
        val encrypted = encrypt.doFinal(token)
        record.replaceContents { output ->
            output.write(iv)
            output.write(encrypted)
        }
    }

    private fun generateKey(): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, provider)
        generator.init(KeyGenParameterSpec.Builder(alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .build())
        return generator.generateKey()
    }

    override fun load(): ByteArray {
        // 12-byte IV, bounded username/token record, 16-byte authentication tag.
        require(record.length() in 31L..2077L)
        val input = record.readBytes()
        val key = checkNotNull(keys().getKey(alias, null) as? SecretKey)
        val decrypt = Cipher.getInstance(cipher)
        decrypt.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, input, 0, 12))
        return decrypt.doFinal(input, 12, input.size - 12)
    }

    override fun clear() {
        // Revoke automatic sign-in even if the keystore is temporarily locked.
        val removed = record.delete() || !record.exists()
        keys().deleteEntry(alias)
        check(removed)
    }
}
