# PocketCAD: plans, free tier and the AI model picker

Status: proposal, not implemented. Nothing here adds payments, sign-in or gating yet. Payment provider and
the AGENTS.md rule "no paid services without approval" must be settled first.

## Plans

| | Free | Paid |
|---|---|---|
| Projects | 1 open project | unlimited |
| AI assistant | Visible to everyone. Needs the user's own NVIDIA NIM API key | Built in, with a model picker over the NIM chat models |
| MCP (outside control of the app) | Not offered | Not offered (paused, see below) |
| Price | 0 | Trial ends, then 60 ILS per month for new buyers |

Early buyers (those who pay before the trial ends) keep 30 ILS per month for 12 months.

Decided by the owner (2026-12-10): the annual plan is 12 monthly charges of 30 ILS, not one yearly payment.

Still open: the payment provider. It needs the owner's approval before any code is written (AGENTS.md: no
paid services without approval).

## Upgrade prompt

- Shown now and then, never on the canvas while a sketch or drag is active.
- Lists the paid features with a small crown on each. Dismiss means it does not return for that session.
- Copy is in [the copy section](#copy).

## MCP

Paused. Row F in AGENTS.md stays as the plan, but no MCP button or switch ships in paid or free builds until
it works end to end on the Android device.

## AI model picker

Checked against the live NIM endpoint `GET https://integrate.api.nvidia.com/v1/models` on 2026-12-10.

- The endpoint returns 33 models. Most are not chat models: embeddings, rerankers, safety guards, a video
  detector, a calibration model. The picker must filter to chat models, or it shows many useless entries.
- Chat models tested with one short non-streaming request (`max_tokens` 32):
  - `z-ai/glm-5.3-flash`: no response within 90 seconds.
  - `stepfun-ai/step-5-preview`: HTTP 200 in 1.1 s, but `content` was null and `finish_reason` was `length`.
    The model spent all 32 tokens on hidden reasoning. The app needs a larger `max_tokens` for this model.
  - `moonshotai/kimi-k3.1-pro`: HTTP 503 "Overloaded" after 15 s.
- Not tested: vision input, streaming, longer answers, rate limits.

Conclusion: the picker is usable only if it (1) filters to chat models, (2) has a default that works, (3) sets
`max_tokens` high enough for reasoning models, (4) retries once and then shows a clear error and offers
another model. Three out of three test models did not return a usable answer in a short time, so NIM
availability is the main risk for the paid AI feature.

## Keys

- The three `.env` files in `Downloads` contain live NVIDIA keys, which were shown in chat. Rotate them in
  the NVIDIA console. Do not put any key in the repo or the app build.
- The free tier stores the user's own key on the device. AGENTS.md says "no secret keys in the app": this
  is a user-entered key, not a shipped one, so the rule needs the owner's confirmation.

## Copy

Hebrew (for users) and English (for the store and the repo).

**Trial ending (Hebrew)**
> ההגרסה המלאה של PocketCAD תצא מתקופת הניסיון בקרוב. מי ששילם לפני כן ישלם 30 ₪ לחודש למשך 12 חודשים.
> מי שלא שילם עד אז ישלם 60 ₪ לחודש. הפרויקט הראשון שלך נשאר פתוח בחינם.

**Trial ending (English)**
> The full PocketCAD leaves its trial soon. If you pay before then, you keep 30 ILS a month for 12 months.
> After that, new subscribers pay 60 ILS a month. Your first project stays free.

**Upgrade prompt (Hebrew)**
> שדרג לפרו: פרויקטים ללא הגבלה, עוזר AI מובנה עם בחירת מודל, ב-30 ₪ לחודש.
> [עכשיו] [לא עכשיו]

**Upgrade prompt (English)**
> Go Pro: unlimited projects and a built-in AI assistant with a model picker, for 30 ILS a month.
> [Upgrade] [Not now]

**Free tier AI note (Hebrew)**
> העוזר AI זמין בחינם עם מפתח NVIDIA משלך. בגרסה בתשלום המפתח מובנה.

**Free tier AI note (English)**
> The AI assistant is free with your own NVIDIA key. The paid plan includes it built in.

Prices and the 12-month rule need the owner's final approval before the copy ships.
