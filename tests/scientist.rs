use std::sync::{Arc, Mutex};

use scientist::{Experiment, ExperimentError, Observation};

#[test]
fn all_candidates_match_by_default() {
    let result = Experiment::new("sum")
        .control(|| 1 + 2)
        .candidate("fast", || 3)
        .candidate("table", || [1, 2].iter().sum())
        .run()
        .expect("experiment runs");

    assert_eq!(result.name(), "sum");
    assert!(result.enabled());
    assert_eq!(*result.control(), 3);
    assert_eq!(result.observations().len(), 2);
    assert_eq!(
        result.observations()[0],
        Observation {
            candidate: "fast".to_string(),
            value: 3,
            matched: true,
        }
    );
    assert_eq!(
        result.observations()[1],
        Observation {
            candidate: "table".to_string(),
            value: 3,
            matched: true,
        }
    );
    assert!(result.mismatches().is_empty());
    assert!(result.matched());
}

#[test]
fn mismatch_is_recorded_without_failing_by_default() {
    let result = Experiment::new("pricing")
        .control(|| 10)
        .candidate("new", || 11)
        .run()
        .expect("mismatches are ignored by default");

    assert!(result.enabled());
    assert_eq!(*result.control(), 10);
    assert!(!result.matched());
    assert_eq!(result.observations().len(), 1);
    assert_eq!(
        result.observations()[0],
        Observation {
            candidate: "new".to_string(),
            value: 11,
            matched: false,
        }
    );
    let mismatches = result.mismatches();
    assert_eq!(mismatches.len(), 1);
    assert_eq!(mismatches[0].candidate, "new");
    assert_eq!(mismatches[0].value, 11);
}

#[test]
fn control_runs_first_then_candidates_in_registration_order() {
    let log: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(Vec::new()));
    let record = |label: &'static str, value: i32| {
        let log = Arc::clone(&log);
        move || {
            log.lock().unwrap().push(label);
            value
        }
    };

    let result = Experiment::new("order")
        .control(record("control", 1))
        .candidate("first", record("first", 1))
        .candidate("second", record("second", 2))
        .candidate("third", record("third", 1))
        .run()
        .expect("experiment runs");

    assert_eq!(
        *log.lock().unwrap(),
        vec!["control", "first", "second", "third"]
    );
    assert_eq!(result.observations().len(), 3);
    let names: Vec<&str> = result
        .observations()
        .iter()
        .map(|observation| observation.candidate.as_str())
        .collect();
    assert_eq!(names, vec!["first", "second", "third"]);
    let flags: Vec<bool> = result
        .observations()
        .iter()
        .map(|observation| observation.matched)
        .collect();
    assert_eq!(flags, vec![true, false, true]);
    assert!(!result.matched());
    assert_eq!(result.mismatches().len(), 1);
    assert_eq!(result.mismatches()[0].candidate, "second");
    assert_eq!(result.mismatches()[0].value, 2);
}

#[test]
fn custom_comparator_overrides_equality() {
    let result = Experiment::new("case-insensitive")
        .control(|| String::from("Hello"))
        .candidate("lower", || String::from("hello"))
        .compare(|control, candidate| control.eq_ignore_ascii_case(candidate))
        .run()
        .expect("experiment runs");

    assert!(result.matched());
    assert!(result.observations()[0].matched);
    assert!(result.mismatches().is_empty());

    let default_result = Experiment::new("exact")
        .control(|| String::from("Hello"))
        .candidate("lower", || String::from("hello"))
        .run()
        .expect("experiment runs");
    assert!(!default_result.matched());
    assert_eq!(default_result.mismatches().len(), 1);
}

#[test]
fn comparator_receives_control_then_candidate() {
    let seen = Arc::new(Mutex::new(Vec::<(i32, i32)>::new()));
    let sink = Arc::clone(&seen);
    let result = Experiment::new("args")
        .control(|| 10)
        .candidate("candidate", || 20)
        .compare(move |control, candidate| {
            sink.lock().unwrap().push((*control, *candidate));
            true
        })
        .run()
        .expect("experiment runs");

    assert!(result.matched());
    assert_eq!(*seen.lock().unwrap(), vec![(10, 20)]);
}

#[test]
fn raise_on_mismatch_reports_every_failing_candidate_and_runs_all() {
    let log: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(Vec::new()));
    let record = |label: &'static str, value: i32| {
        let log = Arc::clone(&log);
        move || {
            log.lock().unwrap().push(label);
            value
        }
    };

    let error = Experiment::new("rollout")
        .control(record("control", 1))
        .candidate("a", record("a", 2))
        .candidate("b", record("b", 1))
        .candidate("c", record("c", 3))
        .raise_on_mismatch()
        .run()
        .expect_err("mismatches raise");

    assert_eq!(
        error,
        ExperimentError::Mismatch {
            experiment: "rollout".to_string(),
            candidates: vec!["a".to_string(), "c".to_string()],
        }
    );
    assert_eq!(*log.lock().unwrap(), vec!["control", "a", "b", "c"]);
    let message = error.to_string();
    assert!(message.contains("rollout"), "message: {message}");
    assert!(message.contains("a, c"), "message: {message}");
}

#[test]
fn raise_on_mismatch_succeeds_when_all_match() {
    let result = Experiment::new("clean")
        .control(|| 5)
        .candidate("five", || 5)
        .raise_on_mismatch()
        .run()
        .expect("all candidates match");

    assert!(result.matched());
    assert_eq!(result.observations().len(), 1);
}

#[test]
fn last_mismatch_mode_wins() {
    let ignored = Experiment::new("ignored")
        .control(|| 1)
        .candidate("two", || 2)
        .raise_on_mismatch()
        .ignore_mismatches()
        .run()
        .expect("ignore after raise wins");
    assert!(!ignored.matched());
    assert_eq!(ignored.mismatches().len(), 1);

    let raised = Experiment::new("raised")
        .control(|| 1)
        .candidate("two", || 2)
        .ignore_mismatches()
        .raise_on_mismatch()
        .run();
    assert!(matches!(
        raised,
        Err(ExperimentError::Mismatch { ref experiment, ref candidates })
            if experiment == "raised" && candidates == &vec!["two".to_string()]
    ));
}

#[test]
fn disabled_experiment_runs_only_the_control() {
    let log: Arc<Mutex<Vec<&'static str>>> = Arc::new(Mutex::new(Vec::new()));
    let control_log = Arc::clone(&log);
    let candidate_log = Arc::clone(&log);

    let result = Experiment::new("off")
        .enabled(false)
        .control(move || {
            control_log.lock().unwrap().push("control");
            7
        })
        .candidate("never", move || {
            candidate_log.lock().unwrap().push("candidate");
            8
        })
        .run()
        .expect("disabled experiment runs the control");

    assert_eq!(*log.lock().unwrap(), vec!["control"]);
    assert_eq!(result.name(), "off");
    assert!(!result.enabled());
    assert_eq!(*result.control(), 7);
    assert!(result.observations().is_empty());
    assert!(result.mismatches().is_empty());
    assert!(result.matched());
}

#[test]
fn enabled_call_is_last_wins() {
    let log = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let control_log = Arc::clone(&log);
    let candidate_log = Arc::clone(&log);

    let result = Experiment::new("reenabled")
        .enabled(false)
        .enabled(true)
        .control(move || {
            control_log.lock().unwrap().push("control");
            1
        })
        .candidate("candidate", move || {
            candidate_log.lock().unwrap().push("candidate");
            1
        })
        .run()
        .expect("experiment runs");

    assert_eq!(*log.lock().unwrap(), vec!["control", "candidate"]);
    assert!(result.enabled());
    assert_eq!(result.observations().len(), 1);
    assert!(result.matched());
}

#[test]
fn missing_control_is_an_error() {
    let error = Experiment::<i32>::new("empty")
        .candidate("never", || 1)
        .run()
        .expect_err("no control");

    assert_eq!(error, ExperimentError::MissingControl("empty".to_string()));
    assert_eq!(
        Experiment::<i32>::new("empty")
            .run()
            .expect_err("no control"),
        ExperimentError::MissingControl("empty".to_string())
    );
    assert!(error.to_string().contains("empty"));
}

#[test]
fn into_control_returns_the_control_value() {
    let result = Experiment::new("owned")
        .control(|| String::from("control value"))
        .candidate("clone", || String::from("control value"))
        .run()
        .expect("experiment runs");

    assert_eq!(result.control(), "control value");
    assert!(result.matched());
    assert_eq!(result.into_control(), "control value");
}

#[test]
fn result_and_observation_are_clone_and_eq() {
    let build = || {
        Experiment::new("eq")
            .control(|| 1)
            .candidate("one", || 1)
            .run()
            .expect("experiment runs")
    };
    let first = build();
    let second = build();
    assert_eq!(first, second);
    assert_eq!(first.clone(), second);

    let observation = Observation {
        candidate: "one".to_string(),
        value: 1,
        matched: true,
    };
    assert_eq!(observation.clone(), observation);
    assert!(format!("{first:?}").contains("ExperimentResult"));
    assert!(format!("{observation:?}").contains("Observation"));
}

#[test]
fn custom_comparator_mismatch_is_reported() {
    let result = Experiment::new("ranges")
        .control(|| 10_i32)
        .candidate("too-high", || 30_i32)
        .candidate("near", || 12_i32)
        .compare(|control, candidate| (candidate - control).abs() <= 2)
        .run()
        .expect("experiment runs");

    assert!(!result.matched());
    let mismatches = result.mismatches();
    assert_eq!(mismatches.len(), 1);
    assert_eq!(mismatches[0].candidate, "too-high");
    assert_eq!(mismatches[0].value, 30);
    assert!(result.observations()[1].matched);
}

#[test]
fn disabled_experiment_skips_raise_mode_comparator_and_candidates() {
    let compared = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = std::sync::Arc::clone(&compared);
    let result = Experiment::new("off")
        .enabled(false)
        .raise_on_mismatch()
        .control(|| 1_i32)
        .candidate("two", || 2_i32)
        .compare(move |left, right| {
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
            left == right
        })
        .run()
        .unwrap();
    assert!(!result.enabled());
    assert!(result.observations().is_empty());
    assert!(result.matched());
    assert!(!compared.load(std::sync::atomic::Ordering::SeqCst));

    let missing = Experiment::<i32>::new("off")
        .enabled(false)
        .run()
        .unwrap_err();
    assert_eq!(missing, ExperimentError::MissingControl("off".to_string()));
}

#[test]
fn duplicate_and_empty_candidate_names_are_preserved_in_mismatch_error() {
    let error = Experiment::new("dup")
        .control(|| 1)
        .candidate("same", || 2)
        .candidate("", || 3)
        .candidate("same", || 4)
        .raise_on_mismatch()
        .run()
        .unwrap_err();
    assert_eq!(
        error,
        ExperimentError::Mismatch {
            experiment: "dup".to_string(),
            candidates: vec!["same".to_string(), String::new(), "same".to_string()],
        }
    );
    assert_eq!(
        error.to_string(),
        "experiment `dup` mismatched on candidate(s): same, , same"
    );
}

#[test]
fn empty_candidate_list_and_empty_name_are_valid() {
    let result = Experiment::new("").control(|| 5_i32).run().expect("runs");
    assert_eq!(result.name(), "");
    assert_eq!(*result.control(), 5);
    assert!(result.observations().is_empty());
    assert!(result.mismatches().is_empty());
    assert!(result.matched());
}
