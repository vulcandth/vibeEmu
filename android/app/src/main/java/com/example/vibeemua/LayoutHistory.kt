package com.example.vibeemua

import android.os.Bundle
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.Saver

/** Each orientation owns a draft. Undo and redo use whole gestures, including
 * a drag that passes through many snap points or a continuous slider change. */
@Stable
internal class LayoutHistory(initial: PadLayout?) {
    private data class Step(val record: PadLayout?, val keys: Set<Control>)
    private val past = mutableStateListOf<Step>()
    private val future = mutableStateListOf<Step>()
    private var current by mutableStateOf(Step(initial, emptySet()))
    private var start: Step? = null
    var multiple by mutableStateOf(false)
    val canUndo get() = past.isNotEmpty() || start != null
    val canRedo get() = future.isNotEmpty() && start == null
    val record get() = current.record

    fun selection(layout: PadLayout): Set<Control> {
        val keys = current.keys.intersect(layout.parts.keys)
        return keys.ifEmpty { layout.members(if (Control.A in layout.parts) Control.A else Control.Screen) }
    }

    fun select(layout: PadLayout, key: Control, toggle: Boolean = false): Set<Control> {
        finish()
        val selected = selection(layout)
        val group = layout.members(key)
        val keys = when {
            !multiple || key == Control.Screen || Control.Screen in selected -> group
            toggle && key in selected && selected.size > group.size -> selected - group
            else -> selected + group
        }
        current = current.copy(keys = keys)
        if (key == Control.Screen) multiple = false
        return keys
    }

    fun preview(next: PadLayout, keys: Set<Control>) {
        if (next == record) return
        if (start == null) start = current
        current = Step(next, keys)
    }

    fun finish() {
        val before = start ?: return
        start = null
        if (before.record == current.record) return
        past.add(before)
        if (past.size > LIMIT) past.removeAt(0)
        future.clear()
    }

    fun commit(next: PadLayout, keys: Set<Control> = emptySet()) {
        finish()
        preview(next, keys)
        finish()
        multiple = false
    }

    fun undo() = travel(past, future)
    fun redo() = travel(future, past)

    private fun travel(from: MutableList<Step>, to: MutableList<Step>) {
        finish()
        if (from.isEmpty()) return
        to.add(current)
        current = from.removeAt(from.lastIndex)
        multiple = false
    }

    companion object {
        private const val LIMIT = 16
        private fun Step.bundle() = Bundle().apply {
            putString("record", record?.encode())
            putStringArrayList("keys", ArrayList(keys.map { it.id }))
        }
        private fun Bundle.step(): Step {
            val ids = getStringArrayList("keys").orEmpty()
            return Step(PadLayout.decode(getString("record")), ids.mapNotNull { id ->
                Control.entries.firstOrNull { it.id == id }
            }.toSet())
        }

        val saver = Saver<LayoutHistory, Bundle>(
            save = { state ->
                // Rotation can interrupt a gesture before the final pointer event.
                val undo = (state.past + listOfNotNull(state.start)).takeLast(LIMIT)
                Bundle().apply {
                    putBundle("current", state.current.bundle())
                    putBoolean("multiple", state.multiple)
                    putInt("undo", undo.size)
                    val redo = if (state.start == null) state.future.toList() else emptyList()
                    putInt("redo", redo.size)
                    undo.forEachIndexed { i, step -> putBundle("u$i", step.bundle()) }
                    redo.forEachIndexed { i, step -> putBundle("r$i", step.bundle()) }
                }
            },
            restore = { data ->
                LayoutHistory(null).apply {
                    current = data.getBundle("current")!!.step()
                    multiple = data.getBoolean("multiple")
                    repeat(data.getInt("undo")) { past.add(data.getBundle("u$it")!!.step()) }
                    repeat(data.getInt("redo")) { future.add(data.getBundle("r$it")!!.step()) }
                }
            },
        )
    }
}
