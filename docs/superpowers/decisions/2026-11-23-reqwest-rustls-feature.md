# reqwest features for the AI client

- **Decision** — `reqwest` 0.13 with `default-features = false` and features `json` and `rustls`. No `system-proxy`, no `http2`, no `charset`.
- **Context** — The plan says "`reqwest` (rustls)". In 0.13 the feature is named `rustls` (`rustls-tls` no longer exists), and the defaults pull in native-tls and more.
- **Options considered** — Default features (native TLS via the OS); `rustls` only (chosen); `rustls` plus `system-proxy` and `http2`.
- **Reasoning** — The plan asks for rustls, which also avoids an OpenSSL dependency on Linux builds. The endpoint is usually `http://localhost`, so HTTP/1.1 is enough. Fewer features, fewer crates.
- **Impact** — The client does not read `HTTP_PROXY` / `HTTPS_PROXY` from the environment. An owner behind a proxy for a remote endpoint would need `system-proxy` added. Task 9's offline check (dead proxy port) is not affected: nothing here reads those variables.
- **Next steps** — If a proxy is ever needed, add the `system-proxy` feature (no new crate family). Developer, a later task.
