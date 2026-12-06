//! Isolated executable model of a synchronous hook lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Point {
    Before(usize),
    Handler,
    After(usize),
    Finally(usize),
    Output,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
enum Order {
    Early,
    Deferred,
}

#[derive(Default, Debug)]
struct Run {
    events: Vec<Point>,
    observed: Vec<(usize, bool)>,
    primary: Option<Point>,
    secondary: Vec<Point>,
    stdout: String,
    stderr: Vec<String>,
}

impl Run {
    fn fail(&mut self, point: Point) {
        if self.primary.is_none() {
            self.primary = Some(point);
            self.stderr.push(format!("primary: {point:?}"));
        } else {
            self.secondary.push(point);
            self.stderr.push(format!("secondary: {point:?}"));
        }
    }

    fn enter(&mut self, point: Point, failures: &[Point]) -> bool {
        self.events.push(point);
        if failures.contains(&point) {
            self.fail(point);
            false
        } else {
            true
        }
    }

    fn emit(&mut self, value: &str, failures: &[Point]) {
        if self.enter(Point::Output, failures) {
            self.stdout.push_str(value);
        }
    }
}

fn execute(order: Order, failures: &[Point]) -> Run {
    let mut run = Run::default();
    let mut started = Vec::new();
    let mut result = None;
    for index in [1, 2, 3] {
        // Candidate: "initiated" includes the before-hook that failed.
        started.push(index);
        if !run.enter(Point::Before(index), failures) {
            break;
        }
    }
    if run.primary.is_none() {
        if failures.contains(&Point::Cancel) {
            run.enter(Point::Cancel, failures);
        } else {
            let ok = run.enter(Point::Handler, failures);
            result = ok.then_some("answer\n");
            // Candidate: observers run after handler success or failure. The handler result
            // is immutable and distinct from accumulated lifecycle errors.
            for &index in started.iter().rev() {
                run.observed.push((index, result.is_some()));
                run.enter(Point::After(index), failures);
            }
        }
    }
    if matches!(order, Order::Early)
        && let Some(value) = result
        && run.primary.is_none()
    {
        run.emit(value, failures);
    }
    for &index in started.iter().rev() {
        run.enter(Point::Finally(index), failures);
    }
    if matches!(order, Order::Deferred)
        && let Some(value) = result
        && run.primary.is_none()
    {
        run.emit(value, failures);
    }
    run
}

fn main() {
    let cases: &[(&str, &[Point])] = &[
        ("success", &[]),
        ("before", &[Point::Before(2), Point::Finally(2)]),
        ("handler", &[Point::Handler, Point::Finally(1)]),
        ("after", &[Point::After(3), Point::Finally(1)]),
        ("cleanup", &[Point::Finally(3), Point::Finally(1)]),
        ("cancel", &[Point::Cancel, Point::Finally(1)]),
        ("write", &[Point::Output, Point::Finally(1)]),
        ("write-only", &[Point::Output]),
    ];
    for (index, (name, failures)) in cases.iter().enumerate() {
        for order in [Order::Early, Order::Deferred] {
            let run = execute(order, failures);
            println!(
                "{:02} {name}/{order:?}: {:?}; stdout={:?}; stderr={:?}; exit={}",
                index + 1,
                run.events,
                run.stdout,
                run.stderr,
                u8::from(run.primary.is_some())
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_registration_and_reverse_order() {
        let run = execute(Order::Deferred, &[]);
        use Point::*;
        assert_eq!(
            run.events,
            [
                Before(1),
                Before(2),
                Before(3),
                Handler,
                After(3),
                After(2),
                After(1),
                Finally(3),
                Finally(2),
                Finally(1),
                Output
            ]
        );
        assert_eq!(run.observed, [(3, true), (2, true), (1, true)]);
        assert_eq!(run.stdout, "answer\n");
        assert!(run.stderr.is_empty());
    }

    #[test]
    fn failed_before_only_finalizes_initiated_hooks() {
        use Point::*;
        let run = execute(Order::Deferred, &[Before(2), Finally(2)]);
        assert_eq!(run.events, [Before(1), Before(2), Finally(2), Finally(1)]);
        assert_eq!(run.primary, Some(Before(2)));
        assert_eq!(run.secondary, [Finally(2)]);
    }

    #[test]
    fn handler_and_cancel_remain_primary() {
        use Point::*;
        for primary in [Handler, Cancel] {
            let run = execute(Order::Deferred, &[primary, Finally(3), Finally(1)]);
            assert_eq!(run.primary, Some(primary));
            assert_eq!(run.secondary, [Finally(3), Finally(1)]);
            assert!(run.stdout.is_empty());
            assert_eq!(run.events.contains(&After(3)), primary == Handler);
            assert!(run.observed.iter().all(|(_, result)| !result));
        }
    }

    #[test]
    fn an_after_failure_is_not_a_handler_result_transformation() {
        let run = execute(Order::Deferred, &[Point::After(3), Point::Finally(1)]);
        assert!(run.events.contains(&Point::After(2)));
        assert_eq!(run.observed, [(3, true), (2, true), (1, true)]);
        assert_eq!(run.primary, Some(Point::After(3)));
        assert_eq!(run.secondary, [Point::Finally(1)]);
        assert!(run.stdout.is_empty());
    }

    #[test]
    fn cleanup_failure_cannot_retract_early_stdout() {
        let early = execute(Order::Early, &[Point::Finally(3)]);
        let deferred = execute(Order::Deferred, &[Point::Finally(3)]);
        assert_eq!(early.primary, deferred.primary);
        assert_eq!(early.stdout, "answer\n");
        assert!(deferred.stdout.is_empty());
    }

    #[test]
    fn write_failure_has_different_precedence_with_cleanup_failure() {
        let failures = [Point::Output, Point::Finally(1)];
        let early = execute(Order::Early, &failures);
        let late = execute(Order::Deferred, &failures);
        assert_eq!(early.primary, Some(Point::Output));
        assert_eq!(early.secondary, [Point::Finally(1)]);
        assert_eq!(late.primary, Some(Point::Finally(1)));
        assert!(!late.events.contains(&Point::Output));
        assert_eq!(
            execute(Order::Deferred, &[Point::Output]).primary,
            Some(Point::Output)
        );
    }
}
