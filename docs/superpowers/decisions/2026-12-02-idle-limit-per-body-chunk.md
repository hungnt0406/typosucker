# Idle limit applies per chunk when reading a whole body

- **Decision** — Non-streamed bodies (a plain JSON answer and non-2xx error
  bodies) are read with `read_body`: a loop over `resp.chunk()`, each call
  wrapped in the 20 s idle limit. The text is decoded (UTF-8, lossy) and parsed
  or mapped only after the body has fully arrived. The 90 s total limit still
  wraps the whole attempt.
- **Context** — Round 1 review: `idle(cfg, resp.text())` started one idle timer
  for the whole body and never reset it, so a slow but steady JSON download
  longer than 20 s ended as a timeout. FR-008 says 20 s *without data*.
- **Options considered** — (a) keep `resp.text()` and wrap it in the total limit
  only; (b) per-chunk idle timer, as the SSE loop already does.
- **Reasoning** — (a) would drop the idle limit for stalled plain-JSON bodies.
  (b) matches FR-008 and the SSE path, and needs no new dependency. `resp.text()`
  also decodes lossily, and the charset header is ignored by both in practice for
  JSON (UTF-8).
- **Impact** — Slow steady bodies succeed; stalled bodies still end with the
  idle timeout; HTTP errors are mapped from the whole body. A body that is
  never-ending but steady is caught by the 90 s total limit. Tests added in
  `src-tauri/tests/ai_client.rs` use a loopback TCP server.
- **Next steps** — Reviewer re-checks round 1 finding 1.
