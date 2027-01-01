//! One bounded worker owns the host. Stdin stays responsive to ping and cancellation.
use super::protocol::{self, Action, Protocol};
use freeorbit_core::{
    AnalysisErrorCode, AnalysisHost, AnalysisHostRequest, ByteView, MAX_ANALYSIS_HOST_LINE_BYTES,
};
use serde_json::Value;
use std::{
    io::{self, BufRead, Read, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

const MAX_FRAME_BYTES: usize = MAX_ANALYSIS_HOST_LINE_BYTES + 4096;

struct Active {
    id: Value,
    cancelled: Arc<AtomicBool>,
}

struct Job {
    id: Value,
    request: AnalysisHostRequest,
    cancelled: Arc<AtomicBool>,
}

pub(super) fn serve<V: ByteView + Send>(
    mut host: AnalysisHost<V>,
    input: impl BufRead,
    output: impl Write + Send,
) -> io::Result<()> {
    let active = Mutex::new(None);
    let output = Mutex::new(output);
    std::thread::scope(|scope| {
        let (send, receive) = mpsc::sync_channel::<Job>(1);
        let active_worker = &active;
        let output_worker = &output;
        let worker = scope.spawn(move || {
            for job in receive {
                let result = host.execute(job.request, Some(&job.cancelled));
                if !matches!(&result, Err(fault) if fault.code == AnalysisErrorCode::Cancelled) {
                    let reply = protocol::tool_reply(job.id, result);
                    // Clear the busy slot before the response becomes visible. The
                    // next job is still serialized on this same worker.
                    let mut writer = output_worker.lock().map_err(lock_error)?;
                    *active_worker.lock().map_err(lock_error)? = None;
                    emit(&mut *writer, &reply)?;
                } else {
                    *active_worker.lock().map_err(lock_error)? = None;
                }
            }
            Ok(())
        });
        let reading = read_requests(input, &output, &active, &send);
        if let Some(job) = &*active.lock().map_err(lock_error)? {
            job.cancelled.store(true, Ordering::Relaxed);
        }
        drop(send);
        let work = worker
            .join()
            .map_err(|_| io::Error::other("analysis worker panicked"))?;
        reading.and(work)
    })
}

fn read_requests(
    mut input: impl BufRead,
    output: &Mutex<impl Write>,
    active: &Mutex<Option<Active>>,
    sender: &mpsc::SyncSender<Job>,
) -> io::Result<()> {
    let mut protocol = Protocol::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        if (&mut input)
            .take((MAX_FRAME_BYTES + 3) as u64)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(());
        }
        if line.last() == Some(&b'\n') {
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
        }
        if line.len() > MAX_FRAME_BYTES {
            reply(
                output,
                &protocol::error(Value::Null, -32600, "MCP frame exceeds byte limit"),
            )?;
            return Ok(());
        }
        match protocol.route(&line) {
            Action::Ignore => {}
            Action::Reply(value) => reply(output, &value)?,
            Action::Cancel(id) => cancel(active, &id)?,
            Action::Call(id, request) => {
                let queued = {
                    let mut current = active.lock().map_err(lock_error)?;
                    if current.is_some() {
                        false
                    } else {
                        let cancelled = Arc::new(AtomicBool::new(false));
                        *current = Some(Active {
                            id: id.clone(),
                            cancelled: cancelled.clone(),
                        });
                        sender
                            .try_send(Job {
                                id: id.clone(),
                                request,
                                cancelled,
                            })
                            .map_err(|_| io::Error::other("analysis worker is unavailable"))?;
                        true
                    }
                };
                if !queued {
                    reply(
                        output,
                        &protocol::error(
                            id,
                            -32001,
                            "Analysis worker is busy; wait for the active call",
                        ),
                    )?;
                }
            }
        }
    }
}

fn cancel(active: &Mutex<Option<Active>>, id: &Value) -> io::Result<()> {
    if let Some(job) = &*active.lock().map_err(lock_error)?
        && job.id == *id
    {
        job.cancelled.store(true, Ordering::Relaxed);
    }
    Ok(())
}

fn lock_error<T>(_: std::sync::PoisonError<T>) -> io::Error {
    io::Error::other("MCP session state is unavailable")
}

fn reply(output: &Mutex<impl Write>, message: &Value) -> io::Result<()> {
    emit(&mut *output.lock().map_err(lock_error)?, message)
}

fn emit(output: &mut impl Write, message: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *output, message)?;
    output.write_all(b"\n")?;
    output.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    #[test]
    fn cancellation_is_scoped_to_the_matching_request() {
        let flag = Arc::new(AtomicBool::new(false));
        let active = Mutex::new(Some(Active {
            id: json!("active"),
            cancelled: flag.clone(),
        }));
        cancel(&active, &json!("another")).unwrap();
        assert!(!flag.load(Ordering::Relaxed));
        cancel(&active, &json!("active")).unwrap();
        assert!(flag.load(Ordering::Relaxed));
    }

    #[test]
    fn one_pending_job_allows_ping_and_cancel_without_unbounded_queueing() {
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-11-25\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"1\"}}}\r\n",
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"describe_source\"}}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"describe_source\"}}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"ping\"}\n",
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cancelled\",\"params\":{\"requestId\":2}}\n",
        );
        let output = Mutex::new(Vec::new());
        let (send, receive) = mpsc::sync_channel(1);
        read_requests(Cursor::new(input), &output, &Mutex::new(None), &send).unwrap();
        let job = receive.try_recv().unwrap();
        assert_eq!(job.id, 2);
        assert!(job.cancelled.load(Ordering::Relaxed));
        assert!(receive.try_recv().is_err());
        let frames: Vec<Value> = Cursor::new(output.into_inner().unwrap())
            .lines()
            .map(|line| serde_json::from_str(&line.unwrap()).unwrap())
            .collect();
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[1]["id"], 3);
        assert_eq!(frames[1]["error"]["code"], -32001);
        assert_eq!(frames[2]["id"], 4);
        assert_eq!(frames[2]["result"], json!({}));
    }

    #[test]
    fn oversized_frame_fails_once_without_draining_unbounded_input() {
        let mut data = vec![b' '; MAX_FRAME_BYTES + 4096];
        data.push(b'\n');
        let mut input = Cursor::new(data);
        let output = Mutex::new(Vec::new());
        let (send, _receive) = mpsc::sync_channel(1);
        read_requests(&mut input, &output, &Mutex::new(None), &send).unwrap();
        assert_eq!(input.position(), (MAX_FRAME_BYTES + 3) as u64);
        let value: Value = serde_json::from_slice(&output.into_inner().unwrap()).unwrap();
        assert_eq!(value["error"]["code"], -32600);
    }
}
