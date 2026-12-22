package net.aallyn.btt.feedback

import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import net.aallyn.btt.App
import net.aallyn.btt.Core
import net.aallyn.btt.Notices
import net.aallyn.btt.reason
import net.aallyn.btt.t
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** The limits the API sets. */
internal const val SHORTEST = 5
internal const val LONGEST = 2000
internal const val LONGEST_CONTACT = 200

enum class Tone { Info, Good, Bad }

data class Status(val text: String, val tone: Tone)

/** What was typed stays here until it is sent, whether or not the form is open. */
class FeedbackModel(private val scope: CoroutineScope) {
    var category by mutableStateOf("general")
    var message by mutableStateOf("")
        private set
    var contact by mutableStateOf("")
        private set
    var status by mutableStateOf<Status?>(null)
        private set
    var sending by mutableStateOf(false)
        private set
    private var shown = false

    fun type(text: String) {
        message = text.fit(LONGEST)
    }

    fun typeContact(text: String) {
        contact = text.fit(LONGEST_CONTACT)
    }

    fun opened() {
        shown = true
        if (!sending) status = null
    }

    fun closed() {
        shown = false
    }

    fun send() {
        if (sending) return
        val text = message.trim()
        if (text.length < SHORTEST) {
            status = Status(t("feedback.error_too_short"), Tone.Bad)
            return
        }
        sending = true
        status = Status(t("feedback.sending"), Tone.Info)
        scope.launch {
            val result = try {
                post(text, contact.trim())
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Log.w("btt", "feedback: ${e.reason}")
                Outcome.Refused(t("native.feedback_no_answer"))
            }
            sending = false
            val next = when (result) {
                Outcome.Sent -> Status(t("feedback.success"), Tone.Good)
                Outcome.TooMany -> Status(t("feedback.error_rate_limited"), Tone.Bad)
                is Outcome.Refused -> Status("${t("feedback.error_generic")}: ${result.why}", Tone.Bad)
            }
            if (result == Outcome.Sent) {
                message = ""
                contact = ""
            }
            status = next
            if (!shown) Notices.show(next.text, error = next.tone == Tone.Bad)
        }
    }

    private suspend fun post(text: String, contact: String): Outcome {
        val form = JSONArray()
        fun field(name: String, value: String) = form.put(JSONObject().put("name", name).put("value", value))
        field("message", text)
        field("category", category)
        if (contact.isNotEmpty()) field("contact", contact)
        field("app_version", App.version)
        val reply = JSONObject(Core.raw("kiwi_request", "POST", "misc/feedback", JSONObject().put("form", form), t("nav.feedback")))
        return outcome(reply.getInt("status"), reply.getString("body"))
    }
}

/** Cuts to `most` without leaving half of an emoji. */
private fun String.fit(most: Int) = if (length <= most) this else take(most).let { if (it.last().isHighSurrogate()) it.dropLast(1) else it }

internal sealed interface Outcome {
    data object Sent : Outcome
    data object TooMany : Outcome
    data class Refused(val why: String) : Outcome
}

/** Reads the server's own reason out of `{ error: { code, message, request_id } }` when there is one. */
internal fun outcome(status: Int, body: String): Outcome {
    if (status in 200..299) return Outcome.Sent
    val error = try {
        JSONObject(body).optJSONObject("error")
    } catch (_: JSONException) {
        null
    }
    if (status == 429 || error?.optString("code") == "rate_limited") return Outcome.TooMany
    val why = error?.optString("message").orEmpty().ifEmpty { "HTTP $status" }
    val id = error?.optString("request_id").orEmpty()
    return Outcome.Refused(if (id.isEmpty()) why else "$why ($id)")
}
