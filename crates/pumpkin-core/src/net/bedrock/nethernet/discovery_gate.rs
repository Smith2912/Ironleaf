use std::future::Future;

/// Do not construct or poll the discovery binder when discovery is disabled.
pub(super) async fn bind_if_enabled<T, E, F, B>(enabled: bool, binder: B) -> Result<Option<T>, E>
where
    B: FnOnce() -> F,
    F: Future<Output = Result<T, E>>,
{
    if enabled {
        binder().await.map(Some)
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::bind_if_enabled;
    use std::{
        future::{Future, ready},
        pin::pin,
        sync::Arc,
        task::{Context, Poll, Wake, Waker},
    };

    struct NoWake;
    impl Wake for NoWake {
        fn wake(self: Arc<Self>) {}
    }
    fn ready_result<T>(future: impl Future<Output = T>) -> T {
        let waker = Waker::from(Arc::new(NoWake));
        match pin!(future).poll(&mut Context::from_waker(&waker)) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("Pure test fixture unexpectedly waited"),
        }
    }

    #[test]
    fn disabled_does_not_construct_or_poll_binder() {
        let result = ready_result(bind_if_enabled(
            false,
            || -> std::future::Ready<Result<(), &str>> {
                panic!("Disabled discovery must never call its binder")
            },
        ));
        assert_eq!(result, Ok(None));
    }

    #[test]
    fn enabled_retains_successful_binder_value() {
        assert_eq!(
            ready_result(bind_if_enabled(true, || ready(Ok::<_, &str>(17)))),
            Ok(Some(17))
        );
    }

    #[test]
    fn enabled_propagates_original_bind_failure() {
        assert_eq!(
            ready_result(bind_if_enabled(true, || ready(Err::<(), _>("occupied")))),
            Err("occupied")
        );
    }
}
