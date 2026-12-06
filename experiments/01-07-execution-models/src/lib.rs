//! Experimental execution split; not a production handler ABI or cancellation API.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Sync,
    Async,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Missing,
    Cycle,
    AsyncDependency(usize),
    AsyncDisabled,
    MultithreadDisabled,
    Runtime,
}

pub struct Node<'a> {
    pub mode: Mode,
    pub dependencies: &'a [usize],
}

pub fn validate(graph: &[Node<'_>], root: usize, command: Mode) -> Result<(), Error> {
    fn walk(
        graph: &[Node<'_>],
        item: usize,
        command: Mode,
        visits: &mut [u8],
    ) -> Result<(), Error> {
        let node = graph.get(item).ok_or(Error::Missing)?;
        if visits[item] == 1 {
            return Err(Error::Cycle);
        }
        if visits[item] == 2 {
            return Ok(());
        }
        if command == Mode::Sync && node.mode == Mode::Async {
            return Err(Error::AsyncDependency(item));
        }
        visits[item] = 1;
        for &dep in node.dependencies {
            walk(graph, dep, command, visits)?;
        }
        visits[item] = 2;
        Ok(())
    }
    walk(graph, root, command, &mut vec![0; graph.len()])
}

pub fn trace(async_command: bool, multithread: bool) -> Result<&'static str, Error> {
    if !async_command {
        return Ok("sync (ordinary function call)");
    }
    #[cfg(not(feature = "async-execution"))]
    {
        let _ = multithread;
        Err(Error::AsyncDisabled)
    }
    #[cfg(feature = "async-execution")]
    {
        let rt = runtime(multithread)?;
        Ok(rt.block_on(async {
            use tokio::runtime::{Handle, RuntimeFlavor};
            match Handle::current().runtime_flavor() {
                RuntimeFlavor::CurrentThread => "Tokio current_thread",
                RuntimeFlavor::MultiThread => "Tokio multi_thread",
                _ => "unknown runtime flavor",
            }
        }))
    }
}

#[cfg(feature = "async-execution")]
fn runtime(multithread: bool) -> Result<tokio::runtime::Runtime, Error> {
    use tokio::runtime::Builder;
    if multithread {
        #[cfg(not(feature = "multithread"))]
        return Err(Error::MultithreadDisabled);
        #[cfg(feature = "multithread")]
        return Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .map_err(|_| Error::Runtime);
    }
    Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|_| Error::Runtime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_validation_rejects_transitive_async_without_constructing() {
        let graph = [
            Node {
                mode: Mode::Sync,
                dependencies: &[1],
            },
            Node {
                mode: Mode::Sync,
                dependencies: &[2],
            },
            Node {
                mode: Mode::Async,
                dependencies: &[],
            },
        ];
        assert_eq!(
            validate(&graph, 0, Mode::Sync),
            Err(Error::AsyncDependency(2))
        );
        assert_eq!(validate(&graph, 0, Mode::Async), Ok(()));
        assert_eq!(trace(false, false), Ok("sync (ordinary function call)"));
    }

    #[cfg(not(feature = "async-execution"))]
    #[test]
    fn async_is_explicitly_disabled() {
        assert_eq!(trace(true, false), Err(Error::AsyncDisabled));
    }

    #[cfg(feature = "async-execution")]
    #[test]
    fn runtime_defaults_to_current_thread_and_multi_is_explicit() {
        assert_eq!(trace(true, false), Ok("Tokio current_thread"));
        #[cfg(feature = "multithread")]
        assert_eq!(trace(true, true), Ok("Tokio multi_thread"));
        #[cfg(not(feature = "multithread"))]
        assert_eq!(trace(true, true), Err(Error::MultithreadDisabled));
    }

    #[cfg(feature = "async-execution")]
    #[test]
    fn cooperative_signal_and_blocking_abort_are_different() {
        use std::{sync::mpsc, time::Duration};
        use tokio::{sync::oneshot, time::timeout};

        let bound = Duration::from_secs(2);
        runtime(false).unwrap().block_on(async {
            let (stop, stopping) = oneshot::channel::<()>();
            let cooperative = tokio::spawn(async move {
                stopping.await.unwrap();
                "cooperative cleanup observed"
            });
            stop.send(()).unwrap();
            assert_eq!(
                timeout(bound, cooperative).await.unwrap().unwrap(),
                "cooperative cleanup observed"
            );

            let (entered, observed) = oneshot::channel::<()>();
            let (resume, resume_rx) = mpsc::channel::<()>();
            let mut blocking = tokio::task::spawn_blocking(move || {
                entered.send(()).unwrap();
                resume_rx.recv_timeout(bound).unwrap();
                "blocking task exited after its own release"
            });
            timeout(bound, observed).await.unwrap().unwrap();
            blocking.abort();
            assert!(
                timeout(Duration::from_millis(25), &mut blocking)
                    .await
                    .is_err()
            );
            resume.send(()).unwrap();
            assert_eq!(
                timeout(bound, blocking).await.unwrap().unwrap(),
                "blocking task exited after its own release"
            );
        });
    }
}
