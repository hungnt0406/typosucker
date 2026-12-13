# Streaming client: reset on any first-attempt bad answer, and error mapping details

- **Decision** — (1) `Part::Reset` is sent on every first-attempt `BadAnswer`,
  including the plain-JSON fallback, where no part was sent before it. (2) The
  idle limit also wraps the wait for response headers and the read of an error
  or plain-JSON body. (3) A `reqwest` timeout (only `test_connection` sets
  one, from `total_timeout`) maps to `Timeout { idle: false }`. (4) The
  `Display` text of `Timeout` is fixed at "20 seconds" / "90 seconds"; it does
  not read the configured durations. (5) `tests/ui/panel.test.ts` gets the same
  Timeout row change as `errors.test.ts`.
- **Context** — The plan says "On `BadAnswer` in the first attempt: call
  `on_part(Part::Reset)`" and the plan test for the idle limit sets a 200 ms
  limit but expects the text "No answer for 20 seconds". The panel test had a
  row expecting the old 45 s text from a `message: "m"` error, which breaks once
  `errors.ts` shows the server's message.
- **Options considered** — Send `Reset` only when a part was sent (extra state,
  and a reset the panel ignores is harmless); build the message from the real
  durations (contradicts the plan's test).
- **Reasoning** — Closest to the plan and the tests, smallest code.
- **Impact** — A `Reset` may reach the panel when nothing was shown; the panel
  clears an already empty partial. No interface change.
- **Next steps** — Task 4's panel handles `reset` on an empty partial.
