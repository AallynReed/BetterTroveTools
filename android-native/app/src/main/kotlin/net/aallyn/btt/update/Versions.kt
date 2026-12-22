package net.aallyn.btt.update

private val tag = Regex("v?(\\d+(?:\\.\\d+)*)([ab])?", RegexOption.IGNORE_CASE)

/** A release tag. With the same numbers an alpha comes before a beta, and a beta before the stable. */
class Version private constructor(val text: String, private val parts: List<Int>, private val stage: Int) : Comparable<Version> {
    val beta: Boolean get() = stage < STABLE

    override fun compareTo(other: Version): Int {
        for (i in 0 until maxOf(parts.size, other.parts.size)) {
            val order = (parts.getOrElse(i) { 0 }).compareTo(other.parts.getOrElse(i) { 0 })
            if (order != 0) return order
        }
        return stage.compareTo(other.stage)
    }

    companion object {
        private const val STABLE = 2

        fun of(text: String): Version? {
            val match = tag.matchEntire(text.trim()) ?: return null
            val parts = match.groupValues[1].split('.').map { it.toIntOrNull() ?: return null }
            val stage = when (match.groupValues[2].lowercase()) {
                "a" -> 0
                "b" -> 1
                else -> STABLE
            }
            return Version(text.trim().removePrefix("v").removePrefix("V"), parts, stage)
        }
    }
}
