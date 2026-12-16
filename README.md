# scientist

[![CI](https://github.com/Bindles/scientist/actions/workflows/ci.yml/badge.svg)](https://github.com/Bindles/scientist/actions/workflows/ci.yml)

A/B experiments for Rust.

**Ports:** GitHub's [`scientist`](https://github.com/github/scientist) gem: run
a control and one or more candidates, compare the results, and report
mismatches.

Part of [#rustports](https://github.com/Bindles/bindles#rust-ports-rustports).

Online: [GitHub][port-repo] · [Docs][port-docs] ·
[How and why][port-blog] · [Map][port-map].

[port-repo]: https://github.com/Bindles/scientist
[port-docs]: https://bindles-rust-ports-7k5h3q.freebuff.site/docs/scientist
[port-blog]: https://bindles-rust-ports-7k5h3q.freebuff.site/blog/scientist-how-and-why
[port-map]: https://github.com/Bindles/bindles#rust-ports-rustports

## Install

Not on crates.io yet. Use a git dependency:

```toml
[dependencies]
scientist = { git = "https://github.com/Bindles/scientist" }
```

Default dependencies: `thiserror`.

## Why

When you rewrite a hot path you want production evidence, not hope. `scientist`
runs the old code (control) and the new code (candidate) side by side, compares
the results, and lets the control value go back to the caller while the
mismatches are recorded.

## Quick start

```rust
use scientist::Experiment;

let result = Experiment::new("sum")
    .control(|| 1 + 2)
    .candidate("table", || [1, 2].iter().sum())
    .run()
    .expect("experiment runs");

assert!(result.matched());
assert_eq!(*result.control(), 3);
assert_eq!(result.observations().len(), 1);
```

Raise on a mismatch instead of recording it:

```rust
use scientist::{Experiment, ExperimentError};

let error = Experiment::new("rollout")
    .control(|| 1)
    .candidate("new", || 2)
    .raise_on_mismatch()
    .run()
    .unwrap_err();

assert!(matches!(error, ExperimentError::Mismatch { .. }));
```

## API

| Item | Purpose |
|---|---|
| `Experiment::new(name)` | Start a builder: enabled, mismatches ignored, `==` comparator |
| `.control(f)` / `.candidate(name, f)` | Register closures (`FnOnce() -> T`) |
| `.compare(f)` | Override matching with `Fn(&T, &T) -> bool` (control, candidate) |
| `.enabled(bool)` | Disable to run only the control |
| `.ignore_mismatches()` / `.raise_on_mismatch()` | Choose mismatch behaviour (last call wins) |
| `.run()` | Run control, then candidates in order; `Result<ExperimentResult<T>, ExperimentError>` |
| `ExperimentResult` | `name()`, `enabled()`, `control()`, `into_control()`, `observations()`, `mismatches()`, `matched()` |
| `Observation<T>` | `candidate`, `value`, `matched` |
| `ExperimentError` | `MissingControl(name)`, `Mismatch { experiment, candidates }` |

## Behaviour notes

- The control runs first. When enabled, every candidate runs in registration
  order and is compared with the control. The control value is returned in the
  result; candidate values live in `observations`.
- `matched()` is `true` when the experiment is disabled or every observation
  matched. `mismatches()` returns the non-matching observations in order.
- Missing control returns `ExperimentError::MissingControl(name)`.
- Raise mode runs **all** candidates before returning
  `ExperimentError::Mismatch { experiment, candidates }`, where `candidates`
  lists only the mismatching candidate names, in order.
- `.compare(f)` receives `(control, candidate)`; calling it replaces any
  previous comparator.
- `.enabled(false)` still runs the control and returns `enabled() == false`
  with no observations. Candidates and the comparator are skipped, and even
  `raise_on_mismatch()` does not turn a disabled run into an error.
- A missing control always returns `ExperimentError::MissingControl(name)`,
  including when the experiment is disabled. The control check happens before
  the enabled check.
- `.control` and `.compare` use the last closure supplied when called more than
  once; `.enabled` and the mismatch mode use the last call. Candidate names are
  kept verbatim in registration order, including empty or duplicate names; an
  experiment with no candidates is matched.
- `ExperimentResult::matched()` is true when every observation matched (or
  there are no observations). `mismatches()` returns only non-matching
  observations in order.
- Error `Display` output is `experiment \`name\` has no control` for a missing
  control and `experiment \`name\` mismatched on candidate(s): a, b` for a
  raised mismatch; candidate names are joined with `, `.

## Divergences and limits

- `T` must implement `PartialEq + 'static`; non-`PartialEq` result types are not
  supported in 0.1.
- Synchronous and single-threaded: closures are not required to be `Send` or
  `Sync`, and panics inside a candidate are not caught.
- No random candidate ordering, ignore list, clean/transform hook, or publish
  callback; inspect the returned `ExperimentResult` instead.
- Mismatch errors drop the control value (inspect the mismatch through
  `ignore_mismatches` when you need both).

## Tests

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

The suite covers default matching and mismatch recording, execution order,
multiple candidates, custom comparators, raise mode with all candidates run,
mismatch-mode toggles, disabling (including skipped comparator, raise mode and
missing control), empty candidates, duplicate and empty candidate names,
`into_control`, result cloning/equality and error display strings.

## License

MIT. See [LICENSE](LICENSE).
