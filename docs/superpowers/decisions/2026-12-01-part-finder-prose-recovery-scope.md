# Scope of the part finder's recovery from braces in leading prose

- **Decision** — The part finder treats only JSON's four whitespace characters (space, tab, LF, CR) as structural whitespace; that is the last edge case fixed for leading prose. Further strict-JSON edge cases inside a brace-delimited note before the real answer are out of scope for plan task 1.
- **Context** — The review of plan task 1 was rejected three times, each time for a rarer invalid-JSON case in prose before the answer (bad scalars, raw control characters and lone surrogates, then non-JSON whitespace). The owner was asked and chose option A.
- **Options considered** — (A) one more round for the whitespace fix, then approve; (B) accept as is; (C) keep iterating until the reviewer finds nothing.
- **Reasoning** — Models almost never write a brace-delimited note before the answer. When they do, the only effect is that no parts stream; the final parse and retry still decide the result, so correctness is unaffected.
- **Impact** — A remaining rare case can make a check show its result only at the end, as before this feature. No effect on the saved result.
- **Next steps** — Developer fixes the whitespace rule with whole/split/character-feed tests; the reviewer approves unless that fix is wrong or something else in the task scope breaks.
