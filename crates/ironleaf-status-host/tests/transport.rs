//! Prospective synthetic I/O classification only; no socket or fixture execution.
use ironleaf_java::driver::{ReadResult, TransportFault, WriteResult};
use ironleaf_status_host::transport::{map_read_result, map_write_result};
use std::io::{self, ErrorKind};

#[test]
fn read_eof_and_transient_errors_are_distinct_from_transport_faults() {
    assert_eq!(map_read_result(Ok(0)), Ok(ReadResult::Eof));
    assert_eq!(map_read_result(Ok(7)), Ok(ReadResult::Bytes(7)));
    for kind in [ErrorKind::WouldBlock, ErrorKind::Interrupted] {
        assert_eq!(
            map_read_result(Err(io::Error::from(kind))),
            Ok(ReadResult::Pending)
        );
    }
    for kind in [ErrorKind::ConnectionReset, ErrorKind::PermissionDenied] {
        assert_eq!(
            map_read_result(Err(io::Error::from(kind))),
            Err(TransportFault)
        );
    }
}

#[test]
fn writes_preserve_actual_counts_and_leave_zero_detection_to_the_driver() {
    assert_eq!(map_write_result(Ok(0)), Ok(WriteResult::Bytes(0)));
    assert_eq!(map_write_result(Ok(3)), Ok(WriteResult::Bytes(3)));
    for kind in [ErrorKind::WouldBlock, ErrorKind::Interrupted] {
        assert_eq!(
            map_write_result(Err(io::Error::from(kind))),
            Ok(WriteResult::Pending)
        );
    }
    assert_eq!(
        map_write_result(Err(io::Error::from(ErrorKind::BrokenPipe))),
        Err(TransportFault)
    );
}
