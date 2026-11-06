"""Bounded single-pipe Cargo transport; called inside the existing supervisor."""
import os
import signal
import subprocess
import sys

BEGIN = b"IRONLEAF_AB_TEST_LOG_BEGIN_V1\n"
END = b"IRONLEAF_AB_TEST_LOG_END_V1 exit="


def main(argv):
    if not argv:
        return 64
    out = sys.stdout.buffer
    out.write(BEGIN)
    out.flush()
    class Interrupted(Exception):
        def __init__(self, signum):
            self.signum = signum

    def interrupted(signum, _frame):
        # The supervisor owns the process group and signals it once. Never
        # forward here: doing so can deliver a second signal to Cargo.
        raise Interrupted(signum)

    old = {sig: signal.signal(sig, interrupted) for sig in (signal.SIGTERM, signal.SIGINT)}
    try:
        # Both child streams share the supervisor-owned stdout pipe. Do not
        # create a new session: descendants remain in the supervisor's group.
        child = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=out,
                                 stderr=subprocess.STDOUT, close_fds=True)
        rc = child.wait()
        if rc != 0:
            return rc if rc > 0 else 128 - rc
        # This means only immediate Cargo exit, not descendant closure or EOF.
        # The outer owner must establish group quiescence and actual pipe EOF.
        out.write(END + b"0\n")
        out.flush()
        return 0
    except Interrupted as error:
        # The supervisor must stop/reap the group, including any child that
        # started during Popen, and prove EOF. Do not emit a success marker.
        return 128 + error.signum
    finally:
        for sig, handler in old.items():
            signal.signal(sig, handler)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
