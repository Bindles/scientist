//! A/B experiments shaped like GitHub's [`scientist`](https://github.com/github/scientist) gem.
//!
//! An experiment runs a **control** piece of code and one or more **candidates**,
//! compares each candidate result with the control result, and reports the
//! mismatches. The control value is returned to the caller; candidates are
//! observed.
//!
//! ```
//! use scientist::Experiment;
//!
//! let result = Experiment::new("sum")
//!     .control(|| 1 + 2)
//!     .candidate("table", || [1, 2].iter().sum())
//!     .run()
//!     .expect("experiment runs");
//!
//! assert_eq!(result.name(), "sum");
//! assert!(result.matched());
//! assert_eq!(*result.control(), 3);
//! assert_eq!(result.observations().len(), 1);
//! ```
//!
//! By default a mismatch is recorded and the run still succeeds; call
//! [`Experiment::raise_on_mismatch`] to get [`ExperimentError::Mismatch`]
//! instead. All candidates always run in registration order, so a raised
//! mismatch lists every failing candidate.
//!
//! ## Limits
//!
//! - Results must implement [`PartialEq`] (the default comparator uses `==`).
//!   Use [`Experiment::compare`] to override the comparison.
//! - Experiments are synchronous and single-threaded: closures are not required
//!   to be `Send` or `Sync`, and panics inside a candidate are not caught.
//! - There is no random candidate ordering, no ignore list and no publisher
//!   callback; inspect [`ExperimentResult`] directly.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// One candidate's result inside an experiment run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observation<T> {
    /// Name given to the candidate when it was registered.
    pub candidate: String,
    /// Value returned by the candidate.
    pub value: T,
    /// Whether the candidate matched the control under the comparator.
    pub matched: bool,
}

/// The outcome of a finished experiment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExperimentResult<T> {
    name: String,
    enabled: bool,
    control: T,
    observations: Vec<Observation<T>>,
}

impl<T> ExperimentResult<T> {
    /// Experiment name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the experiment was enabled when it ran. Candidates do not run
    /// when this is `false`.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The control value.
    pub fn control(&self) -> &T {
        &self.control
    }

    /// Consume the result and return the control value.
    pub fn into_control(self) -> T {
        self.control
    }

    /// Candidate observations in registration order.
    pub fn observations(&self) -> &[Observation<T>] {
        &self.observations
    }

    /// Observations whose candidate did not match the control.
    pub fn mismatches(&self) -> Vec<&Observation<T>> {
        self.observations
            .iter()
            .filter(|observation| !observation.matched)
            .collect()
    }

    /// `true` when the experiment was disabled or every candidate matched.
    pub fn matched(&self) -> bool {
        !self.enabled
            || self
                .observations
                .iter()
                .all(|observation| observation.matched)
    }
}

/// Errors from running an experiment.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExperimentError {
    /// The experiment has no control closure.
    #[error("experiment `{0}` has no control")]
    MissingControl(String),
    /// The experiment raised because one or more candidates did not match.
    #[error(
        "experiment `{experiment}` mismatched on candidate(s): {}",
        candidates.join(", ")
    )]
    Mismatch {
        /// Experiment name.
        experiment: String,
        /// Names of the mismatching candidates, in registration order.
        candidates: Vec<String>,
    },
}

type ControlFn<T> = Box<dyn FnOnce() -> T>;
type CandidateFn<T> = Box<dyn FnOnce() -> T>;
type Comparator<T> = Box<dyn Fn(&T, &T) -> bool>;

/// Builder for one A/B experiment.
///
/// The builder consumes `self`; register the control and candidates, then call
/// [`Experiment::run`].
pub struct Experiment<T> {
    name: String,
    control: Option<ControlFn<T>>,
    candidates: Vec<(String, CandidateFn<T>)>,
    comparator: Option<Comparator<T>>,
    enabled: bool,
    raise_on_mismatch: bool,
}

impl<T: PartialEq + 'static> Experiment<T> {
    /// Start an experiment with `name`.
    ///
    /// Defaults: enabled, mismatches ignored, `==` comparison.
    pub fn new(name: impl Into<String>) -> Experiment<T> {
        Experiment {
            name: name.into(),
            control: None,
            candidates: Vec::new(),
            comparator: None,
            enabled: true,
            raise_on_mismatch: false,
        }
    }

    /// Set the control closure. The last control set wins.
    pub fn control<F: FnOnce() -> T + 'static>(mut self, f: F) -> Experiment<T> {
        self.control = Some(Box::new(f));
        self
    }

    /// Add a named candidate closure. Candidates run in the order they are added.
    pub fn candidate<F: FnOnce() -> T + 'static>(
        mut self,
        name: impl Into<String>,
        f: F,
    ) -> Experiment<T> {
        self.candidates.push((name.into(), Box::new(f)));
        self
    }

    /// Override the comparator used to decide whether a candidate matches.
    ///
    /// The first argument is the control value, the second is the candidate.
    pub fn compare<F: Fn(&T, &T) -> bool + 'static>(mut self, f: F) -> Experiment<T> {
        self.comparator = Some(Box::new(f));
        self
    }

    /// Enable or disable the experiment. A disabled experiment runs only the
    /// control and returns no observations.
    pub fn enabled(mut self, enabled: bool) -> Experiment<T> {
        self.enabled = enabled;
        self
    }

    /// Record mismatches in the result instead of returning an error.
    ///
    /// This is the default. Calling it after [`Experiment::raise_on_mismatch`]
    /// switches back to ignoring mismatches.
    pub fn ignore_mismatches(mut self) -> Experiment<T> {
        self.raise_on_mismatch = false;
        self
    }

    /// Return [`ExperimentError::Mismatch`] when any candidate does not match.
    ///
    /// All candidates still run before the error is returned.
    pub fn raise_on_mismatch(mut self) -> Experiment<T> {
        self.raise_on_mismatch = true;
        self
    }

    /// Run the experiment.
    ///
    /// The control runs first. When the experiment is enabled, every candidate
    /// runs in registration order and is compared with the control. In raise
    /// mode any mismatch returns [`ExperimentError::Mismatch`] listing every
    /// mismatching candidate; otherwise the complete result is returned.
    pub fn run(self) -> Result<ExperimentResult<T>, ExperimentError> {
        let Experiment {
            name,
            control,
            candidates,
            comparator,
            enabled,
            raise_on_mismatch,
        } = self;

        let Some(control_fn) = control else {
            return Err(ExperimentError::MissingControl(name));
        };
        let control = control_fn();

        if !enabled {
            return Ok(ExperimentResult {
                name,
                enabled: false,
                control,
                observations: Vec::new(),
            });
        }

        let mut observations = Vec::with_capacity(candidates.len());
        let mut mismatching = Vec::new();

        for (candidate, run_candidate) in candidates {
            let value = run_candidate();
            let matched = match comparator.as_ref() {
                Some(compare) => compare(&control, &value),
                None => control == value,
            };
            if !matched {
                mismatching.push(candidate.clone());
            }
            observations.push(Observation {
                candidate,
                value,
                matched,
            });
        }

        if raise_on_mismatch && !mismatching.is_empty() {
            return Err(ExperimentError::Mismatch {
                experiment: name,
                candidates: mismatching,
            });
        }

        Ok(ExperimentResult {
            name,
            enabled: true,
            control,
            observations,
        })
    }
}
