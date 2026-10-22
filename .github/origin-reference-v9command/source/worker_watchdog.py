"""One main-thread handler, fixed worker300s and collector60s absolute cutoffs.
No clock restarts. The collector cutoff is never paused/refreshed across Python,
artifact streaming, JRE augmentation or post-bind identities. Cleanup restores
only the original worker cutoff after that collection phase ends or refuses.
"""
import math
import signal
import time

from capture_profile import Refused, require


class AbsoluteWatchdog:
    def __init__(self, started):
        require(type(started) in (int, float) and math.isfinite(started)
                and 0 <= started <= time.monotonic() < started + 300,
                "original_worker_start")
        require(signal.getitimer(signal.ITIMER_REAL) == (0.0, 0.0), "inactive_initial_watchdog")
        self.started, self.end = started, started + 300
        self.previous = signal.getsignal(signal.SIGALRM)
        self.mode, self.collection_used, self.closed = "worker", False, False
        def expired(signum, frame):
            raise Refused("collector_absolute60_deadline" if self.mode == "collection"
                          else "worker_absolute300_deadline")
        self.handler = expired
        signal.signal(signal.SIGALRM, self.handler)
        self._arm(self.end)

    def _arm(self, absolute):
        require(not self.closed and signal.getsignal(signal.SIGALRM) is self.handler,
                "owned_unchanged_watchdog_handler")
        remaining = absolute - time.monotonic()
        require(0 < remaining <= 300, "remaining_original_absolute_deadline")
        signal.setitimer(signal.ITIMER_REAL, remaining)

    def begin_collection(self):
        require(self.mode == "worker" and not self.collection_used, "single_collection_phase")
        self.collection_used, self.mode = True, "collection"
        self._arm(self.started + 60)
        return self

    def __exit__(self, *unused):
        require(self.mode == "collection" and time.monotonic() < self.started + 60,
                "completed_within_original_collection_cutoff")
        self.finish_collection()

    def finish_collection(self):
        if self.mode == "collection":
            # This never resets the original300s clock or extends collection.
            self.mode = "worker"
            self._arm(self.end)

    def close(self):
        require(not self.closed and signal.getsignal(signal.SIGALRM) is self.handler,
                "owned_final_watchdog_handler")
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, self.previous)
        self.closed = True
