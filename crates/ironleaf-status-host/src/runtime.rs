//! Timed, explicit loopback-only status candidate host. No gameplay or login path.
use crate::{
    config::{
        CONNECTION_LIFETIME, DRAIN_GRACE, HostConfig, LOOP_PAUSE, MAX_CONNECTIONS, SCRATCH_BYTES,
        candidate_limits, connection_limits, status_info, stream_limits, sweep_budget,
    },
    transport::TcpTransport,
};
use ironleaf_java::connections::{
    ConnectionEvent, ConnectionHandle, ConnectionManager, ManagerBuildError, SweepError,
};
use std::{io, net::TcpListener, thread, time::Instant};

#[derive(Debug)]
pub enum HostError {
    AllocationCapacity,
    Manager(ManagerBuildError),
    Bind(io::Error),
    Accept(io::Error),
    Sweep(SweepError),
    Invariant,
    DeadlineOverflow,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HostReport {
    pub accepted: u64,
    pub rejected: u64,
    pub retired: u64,
    pub lifetime_cancelled: u64,
    pub shutdown_cancelled: u64,
    pub transport_faults: u64,
    pub read_operations: u64,
    pub write_operations: u64,
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub frames: u64,
    pub frame_bytes: u64,
    pub discarded_input: u64,
    pub discarded_output_bytes: u64,
    pub discarded_output_frames: u64,
    pub shutdown_errors: u64,
    pub counters_saturated: bool,
}
#[derive(Debug, Clone, Copy)]
struct Tracked {
    handle: ConnectionHandle,
    admitted: Instant,
}

fn add(counter: &mut u64, amount: usize, saturated: &mut bool) {
    let amount = match u64::try_from(amount) {
        Ok(amount) => amount,
        Err(_) => {
            *counter = u64::MAX;
            *saturated = true;
            return;
        }
    };
    match counter.checked_add(amount) {
        Some(value) => *counter = value,
        None => {
            *counter = u64::MAX;
            *saturated = true;
        }
    }
}
fn close(transport: TcpTransport, report: &mut HostReport) {
    if transport.close().is_err() {
        add(
            &mut report.shutdown_errors,
            1,
            &mut report.counters_saturated,
        );
    }
}
fn cancel(
    manager: &mut ConnectionManager<TcpTransport>,
    handle: ConnectionHandle,
    report: &mut HostReport,
) -> Result<(), HostError> {
    let cancelled = manager.cancel(handle).map_err(|_| HostError::Invariant)?;
    add(
        &mut report.discarded_input,
        cancelled.discarded_input,
        &mut report.counters_saturated,
    );
    add(
        &mut report.discarded_output_bytes,
        cancelled.discarded_output_bytes,
        &mut report.counters_saturated,
    );
    add(
        &mut report.discarded_output_frames,
        cancelled.discarded_output_frames,
        &mut report.counters_saturated,
    );
    Ok(())
}
fn retire(
    manager: &mut ConnectionManager<TcpTransport>,
    tracked: &mut Option<Tracked>,
    report: &mut HostReport,
) -> Result<(), HostError> {
    let entry = tracked.as_ref().ok_or(HostError::Invariant)?;
    let transport = manager
        .retire(entry.handle)
        .map_err(|_| HostError::Invariant)?;
    *tracked = None;
    add(&mut report.retired, 1, &mut report.counters_saturated);
    close(transport, report);
    Ok(())
}
/// Bounded best-effort explicit cleanup, also used before returning runtime errors.
fn cleanup(
    manager: &mut ConnectionManager<TcpTransport>,
    tracked: &mut [Option<Tracked>],
    report: &mut HostReport,
) {
    for entry in tracked {
        if let Some(connection) = *entry {
            if cancel(manager, connection.handle, report).is_ok() {
                add(
                    &mut report.shutdown_cancelled,
                    1,
                    &mut report.counters_saturated,
                );
                let _ = retire(manager, entry, report);
            }
        }
    }
    // Any invariant failure leaves residual sockets owned by manager's bounded Drop.
}

pub fn run(config: &HostConfig) -> Result<HostReport, HostError> {
    // All allocation of fixed bookkeeping/event capacity precedes socket bind.
    let mut manager = ConnectionManager::<TcpTransport>::new(
        candidate_limits(),
        stream_limits(),
        SCRATCH_BYTES,
        connection_limits(),
    )
    .map_err(HostError::Manager)?;
    let mut tracked = Vec::new();
    tracked
        .try_reserve_exact(MAX_CONNECTIONS)
        .map_err(|_| HostError::AllocationCapacity)?;
    tracked.resize(MAX_CONNECTIONS, None);
    let mut events: Vec<Option<ConnectionEvent>> = Vec::new();
    events
        .try_reserve_exact(MAX_CONNECTIONS)
        .map_err(|_| HostError::AllocationCapacity)?;
    events.resize(MAX_CONNECTIONS, None);
    let start = Instant::now();
    let deadline = start
        .checked_add(config.run_for())
        .ok_or(HostError::DeadlineOverflow)?;
    let drain_deadline = deadline
        .checked_add(DRAIN_GRACE)
        .ok_or(HostError::DeadlineOverflow)?;
    start
        .checked_add(CONNECTION_LIFETIME)
        .ok_or(HostError::DeadlineOverflow)?;
    let listener = TcpListener::bind(config.bind_address()).map_err(HostError::Bind)?;
    listener.set_nonblocking(true).map_err(HostError::Bind)?;
    let mut listener = Some(listener);
    let mut report = HostReport::default();
    let result = (|| -> Result<(), HostError> {
        loop {
            let now = Instant::now();
            if now >= deadline {
                listener = None;
            }
            if now >= drain_deadline {
                break;
            }
            if let Some(active_listener) = &listener {
                for _ in 0..MAX_CONNECTIONS {
                    if Instant::now() >= deadline {
                        break;
                    }
                    match active_listener.accept() {
                        Ok((stream, _peer)) => {
                            if Instant::now() >= deadline {
                                add(&mut report.rejected, 1, &mut report.counters_saturated);
                                drop(stream);
                                break;
                            }
                            let transport = match TcpTransport::new(stream) {
                                Ok(transport) => transport,
                                Err(_) => {
                                    add(&mut report.rejected, 1, &mut report.counters_saturated);
                                    continue;
                                }
                            };
                            match manager.admit(transport) {
                                Ok(handle) => {
                                    let entry =
                                        tracked.get_mut(handle.slot).ok_or(HostError::Invariant)?;
                                    if entry.is_some() {
                                        return Err(HostError::Invariant);
                                    }
                                    *entry = Some(Tracked {
                                        handle,
                                        admitted: Instant::now(),
                                    });
                                    add(&mut report.accepted, 1, &mut report.counters_saturated);
                                }
                                Err(error) => {
                                    add(&mut report.rejected, 1, &mut report.counters_saturated);
                                    close(error.transport, &mut report);
                                }
                            }
                        }
                        Err(error)
                            if matches!(
                                error.kind(),
                                io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                            ) =>
                        {
                            break;
                        }
                        Err(error) => return Err(HostError::Accept(error)),
                    }
                }
            }
            // Absolute per-connection age never resets on activity.
            for entry in &mut tracked {
                if let Some(connection) = *entry {
                    if Instant::now().duration_since(connection.admitted) >= CONNECTION_LIFETIME {
                        cancel(&mut manager, connection.handle, &mut report)?;
                        add(
                            &mut report.lifetime_cancelled,
                            1,
                            &mut report.counters_saturated,
                        );
                        retire(&mut manager, entry, &mut report)?;
                    }
                }
            }
            if Instant::now() >= deadline {
                listener = None;
            }
            if Instant::now() >= drain_deadline {
                break;
            }
            events.fill(None);
            let sweep = manager
                .sweep(status_info(), sweep_budget(), &mut events)
                .map_err(HostError::Sweep)?;
            let usage = sweep.usage;
            add(
                &mut report.read_operations,
                usage.read_operations,
                &mut report.counters_saturated,
            );
            add(
                &mut report.write_operations,
                usage.write_operations,
                &mut report.counters_saturated,
            );
            add(
                &mut report.read_bytes,
                usage.read_bytes,
                &mut report.counters_saturated,
            );
            add(
                &mut report.write_bytes,
                usage.write_bytes,
                &mut report.counters_saturated,
            );
            add(
                &mut report.frames,
                usage.frames,
                &mut report.counters_saturated,
            );
            add(
                &mut report.frame_bytes,
                usage.frame_bytes,
                &mut report.counters_saturated,
            );
            add(
                &mut report.discarded_input,
                usage.discarded_input,
                &mut report.counters_saturated,
            );
            for event in events.iter().take(sweep.events_written).flatten() {
                if event.report.fault.is_some() {
                    add(
                        &mut report.transport_faults,
                        1,
                        &mut report.counters_saturated,
                    );
                }
            }
            for entry in &mut tracked {
                if let Some(connection) = *entry {
                    let stream = manager
                        .inspect(connection.handle)
                        .map_err(|_| HostError::Invariant)?;
                    if stream.close_reason().is_some() && stream.queued_output_frames() == 0 {
                        retire(&mut manager, entry, &mut report)?;
                    }
                }
            }
            if listener.is_none() && manager.count() == 0 {
                break;
            }
            thread::sleep(LOOP_PAUSE);
        }
        Ok(())
    })();
    // Stop admission before cleanup even on a non-WouldBlock accept failure.
    drop(listener);
    cleanup(&mut manager, &mut tracked, &mut report);
    result?;
    Ok(report)
}
