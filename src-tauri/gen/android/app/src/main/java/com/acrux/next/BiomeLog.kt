package com.acrux.next

/** The tail of a dump is display state. Never replay it as live input. */
internal class BiomeLog {
    private val time = Regex("^\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2}\\.\\d{3}")
    private val join = Regex("! Joining game '[0-9a-fA-F-]{36}' place \\d+")
    private var boundary: String? = null
    private var biome: String? = null
    private var cursor: String? = null

    fun restore(line: String) {
        time.find(line)?.let { cursor = it.value }
        when {
            join.containsMatchIn(line) || line.contains("Client:Disconnect") -> {
                boundary = line
                biome = null
            }
            line.contains("BloxstrapRPC") && boundary?.contains("Client:Disconnect") != true ->
                biome = line
        }
    }

    fun snapshot() = listOfNotNull(boundary, biome)

    // logcat -T includes entries at the specified time. Only pass newer entries.
    fun start() = cursor?.let { "'$it'" } ?: "1"
    fun live(line: String): Boolean {
        if (cursor != null) {
            val stamp = time.find(line)?.value ?: return false
            if (stamp == cursor) return false
            cursor = null
        }
        return line.contains("Joining game") || line.contains("Client:Disconnect") || line.contains("BloxstrapRPC")
    }
}
