# check_text channel, test fixture content type, fake endpoint output

- **Decision** — (1) `check_text` forwards parts with `let _ = on_part.send(p)`:
  a closed channel is ignored and the check goes on. (2) The `sse_server`
  fixture in `commands.rs` tests builds its response with
  `set_body_raw(body, "text/event-stream")`. (3) `scripts/fake-ai.mjs` takes
  `--delay <ms>` anywhere after the port, cuts the compact `JSON.stringify`
  of the answer into about 40 pieces by characters (no character is split),
  and streams only when the request body has `"stream": true`; a body that
  cannot be parsed gets the plain JSON answer. `README.md` documents it.
- **Context** — Task 3 wires the Tauri channel and lets the owner try
  streaming by hand. The plan's `sse_server` comment says "like `server`"; the
  Task 2 decision `2026-12-02-sse-test-helper-and-answer-order.md` already
  found that `set_body_string` replaces the content type, so the client
  would read it as plain JSON.
- **Options considered** — Failing the check when the channel is closed
  (rejected: the panel closing cancels the check by its own route, and a
  history save must not depend on the panel). Using `insert_header` as the plan
  shows (rejected: it does not work with wiremock).
- **Reasoning** — Matches FR-009/FR-010 (the cancel path decides, not the
  channel) and the Task 2 fixture decision.
- **Impact** — No interface change beyond the plan's. Test fixture and
  scripts only, besides the command signature the plan prescribes.
- **Next steps** — Task 4 uses `checkText(text, onPart)`. The owner tries the
  fake endpoint by hand (owner check 1 in Task 6).

## Hand check of the fake endpoint

`node scripts/fake-ai.mjs 8318 --delay 50`, then
`curl -sN -H 'content-type: application/json' -d '{"stream":true}' http://localhost:8318/v1/chat/completions`:

```
data: {"choices":[{"delta":{"content":"{\"detected_language\":\"Englis"}}]}

data: {"choices":[{"delta":{"content":"h\",\"mistakes\":[{\"start\":4,\"e"}}]}

data: {"choices":[{"delta":{"content":"nd\":6,\"wrong\":\"go\",\"fix\":\"we"}}]}
```

With `-d '{}'` (no `stream`) it answers
`{"choices":[{"message":{"content":"{\"detected_language\":\"English\",...`.
