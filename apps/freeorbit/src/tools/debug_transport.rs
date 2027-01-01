//! A capacity-one debugger bridge shared by script and template controllers.
//! Suspension consumes one job worker and checks cancellation every 50 ms.
use freeorbit_core::JobContext;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;

pub(super) struct DebugClient<C, S> {
    commands: mpsc::SyncSender<C>,
    states: mpsc::Receiver<S>,
    pause: Arc<AtomicBool>,
}

pub(super) struct DebugWorker<C, S> {
    commands: mpsc::Receiver<C>,
    states: mpsc::SyncSender<S>,
    pause: Arc<AtomicBool>,
}

pub(super) fn channel<C, S>() -> (DebugClient<C, S>, DebugWorker<C, S>) {
    let (send_command, commands) = mpsc::sync_channel(1);
    let (states, receive_state) = mpsc::sync_channel(1);
    let pause = Arc::new(AtomicBool::new(false));
    (
        DebugClient {
            commands: send_command,
            states: receive_state,
            pause: Arc::clone(&pause),
        },
        DebugWorker {
            commands,
            states,
            pause,
        },
    )
}

impl<C, S> DebugClient<C, S> {
    pub fn poll(&self) -> Option<S> {
        self.states.try_recv().ok()
    }
    pub fn send(&self, command: C) -> Result<(), String> {
        self.commands
            .try_send(command)
            .map_err(|error| format!("Debugger: {error}"))
    }
    pub fn request_pause(&self) {
        self.pause.store(true, Ordering::Relaxed);
    }
    pub fn pause_requested(&self) -> bool {
        self.pause.load(Ordering::Relaxed)
    }
}

impl<C, S> DebugWorker<C, S> {
    pub fn pause_flag(&self) -> &AtomicBool {
        &self.pause
    }
    pub fn suspend(&self, state: S, context: &JobContext) -> Result<C, ()> {
        self.states.try_send(state).map_err(|_| ())?;
        loop {
            if context.is_cancelled() {
                return Err(());
            }
            match self.commands.recv_timeout(Duration::from_millis(50)) {
                Ok(command) => return Ok(command),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(()),
            }
        }
    }
}
