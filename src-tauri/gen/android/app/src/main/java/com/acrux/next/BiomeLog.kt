package com.acrux.next

/** The tail of a dump is display state. Never replay it as live input. */
internal class BiomeLog(private val joinFrom: String? = null) {
    companion object {
        fun timestamp(): String = java.text.SimpleDateFormat(
            "MM-dd HH:mm:ss.SSS", java.util.Locale.US
        ).format(java.util.Date())
    }
    private val time = Regex("^\\d{2}-\\d{2} \\d{2}:\\d{2}:\\d{2}\\.\\d{3}")
    private val join = Regex("! Joining game '[0-9a-fA-F-]{36}' place \\d+")
    private var boundary: String? = null
    private var biome: String? = null
    private var cursor: String? = null
    private var lastLive: String? = null

    fun restore(line: String) {
        val stamp = time.find(line)?.value
        if (stamp != null) cursor = stamp
        if (joinFrom != null && (stamp == null || !afterLaunch(stamp, joinFrom))) return
        when {
            join.containsMatchIn(line) || line.contains("Client:Disconnect") -> {
                boundary = line
                biome = null
            }
            line.contains("BloxstrapRPC") && boundary?.contains("Client:Disconnect") != true ->
                biome = line
        }
    }

    private fun afterLaunch(stamp: String, from: String): Boolean {
        // logcat -v time omits the year.
        if (stamp.startsWith("01-") && from.startsWith("12-")) return true
        if (stamp.startsWith("12-") && from.startsWith("01-")) return false
        return stamp >= from
    }

    fun snapshot() = listOfNotNull(boundary, biome)

    // logcat -T includes entries at the specified time. Only pass newer entries.
    fun start() = cursor?.let { "'$it'" } ?: "1"
    fun live(line: String): Boolean {
        if (!line.contains("Joining game") && !line.contains("Client:Disconnect") && !line.contains("BloxstrapRPC")) return false
        val stamp = time.find(line)?.value ?: return false
        if (stamp == cursor || joinFrom != null && !afterLaunch(stamp, joinFrom)) return false
        val previous = lastLive ?: cursor
        if (previous != null && !afterLaunch(stamp, previous)) return false
        // A join and the first biome may share a millisecond in live output.
        lastLive = stamp
        return true
    }
}
