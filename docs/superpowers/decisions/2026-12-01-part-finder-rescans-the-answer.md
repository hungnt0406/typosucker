# Part finder rescans the whole answer on each push

- **Decision** — `PartFinder::push` appends the piece to the answer text and
  rescans the whole text from the start with a small validating JSON scanner
  (`scan` in `ai_client/stream.rs`). It remembers how many closed values it
  already handled and converts only the new ones into parts.
- **Context** — Task 1 needs parts to be emitted once, in order, whatever the
  piece boundaries are (tested at every byte cut and one character at a time).
  The plan says answers are at most about 10 KB, so rescanning is acceptable,
  and asks to record the approach.
- **Options considered** — (1) A resumable scanner that keeps its state
  between pushes. (2) Rescan from the start on each push. (3) A scanner that
  restarts from the last "safe point" only.
- **Reasoning** — A scan that is a pure function of the text so far makes
  "the result for a longer text starts with the result for a shorter one"
  true by construction, so the split tests cannot fail from state-carrying
  bugs. A 10 KB answer in a few hundred pieces costs about a million
  character steps in total, which is nothing next to a network call. The
  scanner tracks strings, escapes, a stack of object and array frames with the
  current key, and the index in arrays. A value becomes a part only at the
  paths the plan lists (`detected_language`, `mistakes[i]`, `corrected`,
  `styles.<key>`, `suggestions[i]` with `i < 6`). Outside a part-shaped value
  it validates JSON tokens: a scalar must be a number, `true`, `false` or
  `null` (checked with `serde_json` when the token ends); a string must hold
  no raw control character (U+0000 to U+001F); an escape must be one of
  `\" \\ \/ \b \f \n \r \t` or `\u` plus four hex digits; and a `\u`
  high surrogate (D800 to DBFF) must be followed at once by a `\u` low
  surrogate (DC00 to DFFF), which may not stand alone. Between tokens only
  JSON's four whitespace characters (space, tab, LF, CR) are skipped; any
  other character, such as U+00A0, U+000B or U+000C, is a syntax error. On
  any syntax error before the top-level object closes (including an invalid
  scalar or escape, as in prose like `{"note": nope}`), it drops its state and
  restarts at the next `{` (the error character included), as the plan
  requires; parts already sent stay sent. Inside a value that becomes a part,
  the scanner does not validate tokens: `serde_json` rejects the slice and
  only that part is skipped (spec, Failure handling), so the rest of the
  answer still streams. Values are cut out as slices and parsed with `serde_json`, so
  decoding of escapes and the shape check (a mistake without `fix` is skipped)
  are the same as in the final parse. `place` is the final parse's own
  function.
- **Impact** — Simple and easy to test. Cost grows with the square of the
  answer length; fine for 10 KB, would need a resumable scanner for answers
  hundreds of times larger.
- **Next steps** — Task 2 feeds `PartFinder` from the stream. If answers ever
  get much longer, make the scanner resumable.
