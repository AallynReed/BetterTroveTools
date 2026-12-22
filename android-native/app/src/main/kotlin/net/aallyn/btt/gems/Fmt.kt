package net.aallyn.btt.gems

import java.math.BigDecimal
import java.math.MathContext
import java.math.RoundingMode
import kotlin.math.abs
import kotlin.math.floor

/** The web view's number formatting, as native/src/pages/gems_and_builds/fmt.rs has it. */
object Fmt {
    /** The shortest decimal that reads back as `v`. Android's own `toString` can carry extra digits. */
    private fun shortest(v: Double): BigDecimal {
        val exact = BigDecimal(v)
        for (digits in 15..16) {
            val short = exact.round(MathContext(digits, RoundingMode.HALF_EVEN))
            if (short.toDouble() == v) return short.stripTrailingZeros()
        }
        return exact.round(MathContext(17, RoundingMode.HALF_EVEN)).stripTrailingZeros()
    }

    /** `toLocaleString('en-US')` with these fraction digits. */
    fun locale(v: Double, minFrac: Int, maxFrac: Int, grouping: Boolean): String {
        val value = if (v.isFinite()) v else 0.0
        var held = shortest(value).setScale(maxFrac, RoundingMode.HALF_UP)
        if (maxFrac > minFrac) {
            held = held.stripTrailingZeros()
            if (held.scale() < minFrac) held = held.setScale(minFrac)
        }
        return join(value < 0 || 1 / value < 0, held, grouping)
    }

    private fun join(negative: Boolean, v: BigDecimal, grouping: Boolean): String {
        val plain = v.abs().toPlainString()
        val whole = plain.substringBefore('.')
        val frac = plain.substringAfter('.', "")
        val grouped = if (grouping) whole.reversed().chunked(3).joinToString(",").reversed() else whole
        return (if (negative) "-" else "") + grouped + if (frac.isEmpty()) "" else ".$frac"
    }

    /** Grouped with at most 3 decimals, or 8 with high precision. */
    fun num(v: Double, precise: Boolean = false) = locale(v, 0, if (precise) 8 else 3, true)

    fun int(v: Double, precise: Boolean) = if (precise) num(v, true) else locale(round(v), 0, 0, true)

    fun dec(v: Double, digits: Int, precise: Boolean) = if (precise) locale(v, 0, 8, false) else locale(v, digits, digits, false)

    /** `v.toFixed(digits)`. */
    fun fixed(v: Double, digits: Int) = join(v < 0, BigDecimal(v).setScale(digits, RoundingMode.HALF_UP), false)

    /** `Math.round(v)`. */
    fun round(v: Double): Double {
        val low = floor(v)
        return if (v - low >= 0.5) low + 1 else low
    }

    /** `String(v)`. */
    fun js(v: Double): String {
        if (v == 0.0) return "0"
        if (!v.isFinite()) return v.toString()
        val short = shortest(v)
        val exponent = short.precision() - short.scale() - 1
        if (exponent in -6..20) return short.toPlainString()
        val digits = short.unscaledValue().abs().toString()
        val mantissa = if (digits.length > 1) "${digits[0]}.${digits.drop(1)}" else digits
        return "${if (v < 0) "-" else ""}${mantissa}e${if (exponent < 0) "-" else "+"}${abs(exponent)}"
    }

    /** `Number(text)` for a field: blank is 0 and junk is NaN. */
    fun number(text: String): Double = text.trim().let { if (it.isEmpty()) 0.0 else it.toDoubleOrNull() ?: Double.NaN }

    /** The simulator's stat readout. */
    fun stat(v: Double) = locale(round(v * 100) / 100, 0, 3, true)
}
