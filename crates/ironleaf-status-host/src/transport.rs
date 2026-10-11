//! Single-call nonblocking TCP adapter for the bounded candidate driver.
use ironleaf_java::driver::{CandidateTransport, ReadResult, TransportFault, WriteResult};
use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
};

/// Pure syscall-result mapping, also usable by source-only synthetic fixtures.
pub fn map_read_result(result: io::Result<usize>) -> Result<ReadResult, TransportFault> {
    match result {
        Ok(0) => Ok(ReadResult::Eof),
        Ok(count) => Ok(ReadResult::Bytes(count)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(ReadResult::Pending)
        }
        Err(_) => Err(TransportFault),
    }
}
pub fn map_write_result(result: io::Result<usize>) -> Result<WriteResult, TransportFault> {
    match result {
        Ok(count) => Ok(WriteResult::Bytes(count)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(WriteResult::Pending)
        }
        Err(_) => Err(TransportFault),
    }
}

#[derive(Debug)]
pub struct TcpTransport {
    stream: TcpStream,
}
impl TcpTransport {
    /// Failure drops the incoming stream; success establishes nonblocking mode.
    pub fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self { stream })
    }
    /// A failed shutdown still drops this owner's stream. OS effects are not undone.
    pub fn close(self) -> io::Result<()> {
        self.stream.shutdown(Shutdown::Both)
    }
}
impl CandidateTransport for TcpTransport {
    fn read(&mut self, destination: &mut [u8]) -> Result<ReadResult, TransportFault> {
        map_read_result(self.stream.read(destination))
    }
    fn write(&mut self, source: &[u8]) -> Result<WriteResult, TransportFault> {
        map_write_result(self.stream.write(source))
    }
}
