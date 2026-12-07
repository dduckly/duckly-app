# 003: How the bridge starts and feeds views

- **Status:** accepted
- **Context:** Spec section 3.2: GPUI and tokio are two executors; only `bridge/` may touch tokio and the engine.
- **Decisions:**
  1. `main` builds the bridge **before** GPUI starts: a multi-thread tokio runtime (2 workers) and `runtime.block_on(duckly::start(..))`. Opening SQLite is quick, so there is no separate "starting" screen; a failed start shows a red banner in the window and the app keeps running without data.
  2. Each live query becomes a `ViewFeed`: a forwarder task on tokio copies the engine `Subscription` into a `tokio::sync::watch` channel; the GPUI side awaits `ViewFeed::next()` in a `cx.spawn` task. `watch` keeps only the newest snapshot, so a slow UI never works through a backlog. tokio's sync primitives do not need a tokio runtime to be awaited, so the GPUI executor can await them.
  3. Cancellation is a chain of drops: GPUI `Task` → `ViewFeed` → `watch::Sender::closed()` wakes the forwarder → `Subscription` dropped → engine unsubscribes.
  4. tokio features: `rt-multi-thread`, `sync` (spec), plus `macros` (`select!` in the forwarder) and `time` (shutdown timeout, tests). Features of an allowlisted crate, not new crates.
  5. Dropping the bridge stops the engine with a 2 s timeout.
- **Consequences:** The UI code never names tokio; the layering test keeps it that way.
