//! The service: watches for Trove, records while it runs, sends what is due.

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::Result;
use windows_service::service::{ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};

use super::net::{self, Event};
use super::procs::{Running, Watch};
use super::{allowed, data_dir, log, SERVICE};
use crate::spool::{now, Batch, Spool};
use crate::upload;

windows_service::define_windows_service!(ffi_main, service_main);

pub fn start() -> Result<()> {
    Ok(windows_service::service_dispatcher::start(SERVICE, ffi_main)?)
}

fn service_main(_: Vec<OsString>) {
    if let Err(e) = serve() {
        log(&format!("{e:#}"));
    }
}

fn serve() -> Result<()> {
    let (stop, stopped) = channel();
    let status = service_control_handler::register(SERVICE, move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = stop.send(());
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    })?;
    let report = |state, accept, exit| {
        status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: accept,
            exit_code: ServiceExitCode::Win32(exit),
            checkpoint: 0,
            wait_hint: Duration::from_secs(20),
            process_id: None,
        })
    };
    report(ServiceState::Running, ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN, 0)?;
    let done = run(&stopped);
    report(ServiceState::Stopped, ServiceControlAccept::empty(), u32::from(done.is_err()))?;
    done
}

fn run(stopped: &Receiver<()>) -> Result<()> {
    net::startup()?;
    let spool = Spool(data_dir()?.join("captures"));
    let (events, inbox) = sync_channel(4096);
    let recorder = std::thread::spawn({
        let spool = spool.clone();
        move || record(&inbox, &spool)
    });
    let _uploads = uploader(spool);

    let mut watch = Watch::default();
    let mut listeners = Listeners::default();
    loop {
        watch.refresh();
        let playing = !watch.running.read().unwrap().is_empty();
        listeners.update(playing, &watch.running, &events);
        if recorder.is_finished() {
            anyhow::bail!("the recorder stopped");
        }
        events.send(Event::Tick)?;
        if !matches!(stopped.recv_timeout(Duration::from_secs(2)), Err(RecvTimeoutError::Timeout)) {
            break;
        }
    }
    listeners.update(false, &watch.running, &events);
    events.send(Event::Stop)?;
    let _ = recorder.join();
    Ok(())
}

/// One listening thread per local address, only while Trove runs.
#[derive(Default)]
struct Listeners(HashMap<Ipv4Addr, (Arc<AtomicBool>, JoinHandle<()>)>);

impl Listeners {
    fn update(&mut self, playing: bool, running: &Running, events: &SyncSender<Event>) {
        let wanted = if playing { net::addresses().unwrap_or_default() } else { Vec::new() };
        self.0.retain(|addr, (live, thread)| {
            let keep = wanted.contains(addr) && !thread.is_finished();
            live.store(keep, Ordering::Relaxed);
            keep
        });
        for addr in wanted {
            self.0.entry(addr).or_insert_with(|| {
                let live = Arc::new(AtomicBool::new(true));
                let (running, events, flag) = (running.clone(), events.clone(), live.clone());
                let thread = std::thread::spawn(move || {
                    if let Err(e) = net::listen(addr, running, flag, events) {
                        log(&format!("listening: {e}"));
                    }
                });
                (live, thread)
            });
        }
    }
}

/// Writes the packets to disk. Also the one place that deletes a user's
/// captures when they opt out.
fn record(inbox: &Receiver<Event>, spool: &Spool) {
    let mut batches: BTreeMap<String, Batch> = BTreeMap::new();
    let write = |sid: &str, batch: Batch| match spool.write(sid, batch, now()) {
        Ok(0) => {}
        Ok(n) => log(&format!("too much is waiting, so the {n} oldest captures were dropped")),
        Err(e) => log(&format!("saving a capture: {e}")),
    };
    while let Ok(event) = inbox.recv() {
        match event {
            Event::Packet { trove, at, bytes } => {
                if trove.stopped() {
                    continue;
                }
                let batch = batches.entry(trove.sid.clone()).or_insert_with(|| Batch::new(now()));
                batch.add(at, &bytes);
                if batch.is_ready(now()) {
                    write(&trove.sid, batches.remove(&trove.sid).unwrap());
                }
            }
            Event::Tick => {
                for sid in spool.users() {
                    if allowed(&sid) == Some(false) {
                        if let Err(e) = spool.purge(&sid) {
                            log(&format!("deleting captures: {e}"));
                        }
                    }
                }
                batches.retain(|sid, _| allowed(sid) != Some(false));
                let ready: Vec<String> = batches.iter().filter(|(_, b)| b.is_ready(now())).map(|(sid, _)| sid.clone()).collect();
                for sid in ready {
                    write(&sid, batches.remove(&sid).unwrap());
                }
            }
            Event::Stop => {
                for (sid, batch) in std::mem::take(&mut batches) {
                    if allowed(&sid) != Some(false) {
                        write(&sid, batch);
                    }
                }
                return;
            }
        }
    }
}

/// Runs until the returned sender is dropped.
fn uploader(spool: Spool) -> Sender<()> {
    let (quit, wait) = channel::<()>();
    std::thread::spawn(move || {
        let mut last = String::new();
        while let Err(RecvTimeoutError::Timeout) = wait.recv_timeout(Duration::from_secs(600)) {
            let problem = match upload::run(&spool, upload::URL, now(), |sid| allowed(sid) == Some(true), log) {
                Ok(()) => String::new(),
                Err(e) => format!("sending captures: {e:#}"),
            };
            if !problem.is_empty() && problem != last {
                log(&problem);
            }
            last = problem;
        }
    });
    quit
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use super::super::procs::Trove;
    use super::*;
    use crate::packet::tests::build;
    use crate::spool::HOLD_SECONDS;

    #[test]
    fn saves_packets_as_they_came_until_the_user_stops() {
        let (server, client) = ("203.0.113.5:6560".parse().unwrap(), "192.168.1.2:50000".parse().unwrap());
        let dir = tempfile::tempdir().unwrap();
        let spool = Spool(dir.path().into());
        let (events, inbox) = channel();
        let trove = Arc::new(Trove::new("S-1-5-21-0".into()));
        let stopped = Arc::new(Trove::new("S-1-5-21-1".into()));
        stopped.stop();
        let packets = [build(server, client, 1, 18, b""), build(client, server, 1, 24, b"login"), build(server, client, 2, 24, b"chat")];
        for bytes in packets.clone() {
            for trove in [trove.clone(), stopped.clone()] {
                events.send(Event::Packet { trove, at: Duration::from_secs(1_782_000_000), bytes: bytes.clone() }).unwrap();
            }
        }
        events.send(Event::Stop).unwrap();
        record(&inbox, &spool);

        assert_eq!(spool.users(), ["S-1-5-21-0"]);
        assert!(spool.due("S-1-5-21-0", now() + HOLD_SECONDS - 10).is_empty());
        let files = spool.due("S-1-5-21-0", now() + HOLD_SECONDS);
        assert_eq!(files.len(), 1);
        let mut pcap = Vec::new();
        flate2::read::GzDecoder::new(std::fs::File::open(&files[0]).unwrap()).read_to_end(&mut pcap).unwrap();
        let mut rest = &pcap[24..];
        for p in &packets {
            assert_eq!(&rest[16..16 + p.len()], p);
            rest = &rest[16 + p.len()..];
        }
        assert!(rest.is_empty());
    }
}
