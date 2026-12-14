//! Supervisor del sidecar Node: lo lanza, traduce su NDJSON a `SourceMessage`, le envía
//! comandos y, si muere, lo reinicia solo (backoff exponencial con jitter) restaurando
//! la conexión que el usuario tenía pedida.

use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

use super::protocol::{LogLevel, SidecarCommand, SidecarMessage};
use super::{ConnectTarget, LiveSource, SourceMessage, StatusUpdate};
use crate::error::{AppError, Result};
use crate::source::protocol::ConnectionState;

/// Un proceso del sidecar ya lanzado, visto como canales (así se puede simular en tests).
pub struct ProcessHandle {
    pub output: mpsc::Receiver<ProcessOutput>,
    pub stdin: mpsc::Sender<String>,
    pub kill: Box<dyn FnOnce() + Send>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessOutput {
    Stdout(String),
    Stderr(String),
    Exited(Option<i32>),
}

/// Lanza el proceso del sidecar. La implementación real vive en `tauri_spawner`.
pub trait Spawner: Send + Sync + 'static {
    fn spawn(&self) -> Result<ProcessHandle>;
}

#[derive(Debug, Clone, Copy)]
pub struct RestartConfig {
    pub base: Duration,
    pub max: Duration,
    /// Si el proceso vivió al menos esto, se considera sano y el backoff se reinicia.
    pub healthy_after: Duration,
}

impl Default for RestartConfig {
    fn default() -> Self {
        Self {
            base: Duration::from_secs(1),
            max: Duration::from_secs(60),
            healthy_after: Duration::from_secs(30),
        }
    }
}

/// Backoff exponencial con jitter: entre `cap/2` y `cap`, con `cap = min(max, base·2^intento)`.
pub fn backoff_delay(attempt: u32, base: Duration, max: Duration, jitter: f64) -> Duration {
    let exp = base.saturating_mul(2u32.saturating_pow(attempt.min(30)));
    exp.min(max).mul_f64(0.5 + 0.5 * jitter.clamp(0.0, 1.0))
}

/// Tiempo que se le da al sidecar para cerrar por sí mismo tras el comando `shutdown` antes de matarlo.
pub const STOP_GRACE: Duration = Duration::from_secs(2);
/// Tras matarlo, cuánto se espera a que el sistema confirme que el proceso terminó.
const KILL_WAIT: Duration = Duration::from_secs(1);

enum Control {
    Connect(ConnectTarget),
    Disconnect,
    /// Detener el proceso y terminar el supervisor. Se avisa por el canal cuando el proceso ya no existe.
    Shutdown(Option<oneshot::Sender<()>>),
    /// Detener el proceso sin olvidar la conexión pedida y esperar a `Resume` (p. ej. mientras se instala una
    /// actualización, que necesita sobrescribir el ejecutable del sidecar). Se avisa cuando el proceso ya no existe.
    Suspend(oneshot::Sender<()>),
    Resume,
}

/// `LiveSource` respaldada por el sidecar.
pub struct SidecarSource {
    ctl: mpsc::UnboundedSender<Control>,
}

impl SidecarSource {
    /// Arranca el supervisor. Debe llamarse dentro de un runtime de Tokio.
    pub fn start<S: Spawner>(
        spawner: S,
        out: mpsc::Sender<SourceMessage>,
        cfg: RestartConfig,
    ) -> Self {
        let (ctl, rx) = mpsc::unbounded_channel();
        let supervisor = Supervisor {
            spawner,
            out,
            cfg,
            desired: None,
            attempt: 0,
        };
        tokio::spawn(supervisor.run(rx));
        Self { ctl }
    }

    /// Pide detener el sidecar y el supervisor, sin esperar.
    pub fn shutdown(&self) {
        let _ = self.ctl.send(Control::Shutdown(None));
    }

    /// Detiene el sidecar y el supervisor y espera (como mucho `timeout`) a que el proceso haya terminado.
    /// Devuelve `false` si se agotó el tiempo.
    pub async fn shutdown_and_wait(&self, timeout: Duration) -> bool {
        let (tx, rx) = oneshot::channel();
        if self.ctl.send(Control::Shutdown(Some(tx))).is_err() {
            return true; // El supervisor ya no existe: tampoco el proceso.
        }
        tokio::time::timeout(timeout, rx).await.is_ok()
    }

    /// Detiene el proceso del sidecar (recordando la conexión pedida) y espera, como mucho `timeout`, a que haya
    /// terminado. Se vuelve a lanzar con [`Self::resume`]. Devuelve `false` si se agotó el tiempo.
    pub async fn suspend(&self, timeout: Duration) -> bool {
        let (tx, rx) = oneshot::channel();
        if self.ctl.send(Control::Suspend(tx)).is_err() {
            return true;
        }
        tokio::time::timeout(timeout, rx).await.is_ok()
    }

    /// Vuelve a lanzar el sidecar tras [`Self::suspend`] y restaura la conexión pedida. Sin suspender, no hace nada.
    pub fn resume(&self) {
        let _ = self.ctl.send(Control::Resume);
    }

    fn send(&self, c: Control) -> Result<()> {
        self.ctl
            .send(c)
            .map_err(|_| AppError::Sidecar("el supervisor del sidecar no está activo".into()))
    }
}

#[async_trait]
impl LiveSource for SidecarSource {
    async fn connect(&self, target: ConnectTarget) -> Result<()> {
        self.send(Control::Connect(target))
    }

    async fn disconnect(&self) -> Result<()> {
        self.send(Control::Disconnect)
    }
}

enum SessionEnd {
    Shutdown,
    Suspended,
    Died(Option<i32>),
}

/// Qué hacer cuando el supervisor sale de una espera.
enum Next {
    Spawn,
    Terminate,
}

struct Supervisor<S> {
    spawner: S,
    out: mpsc::Sender<SourceMessage>,
    cfg: RestartConfig,
    /// Conexión que el usuario tiene pedida; se restaura tras reiniciar el sidecar.
    desired: Option<ConnectTarget>,
    attempt: u32,
}

impl<S: Spawner> Supervisor<S> {
    async fn run(mut self, mut ctl: mpsc::UnboundedReceiver<Control>) {
        loop {
            let reason = match self.spawner.spawn() {
                Ok(proc) => {
                    let started = Instant::now();
                    let end = self.session(proc, &mut ctl).await;
                    match end {
                        SessionEnd::Shutdown => return,
                        SessionEnd::Suspended => match self.suspended(&mut ctl).await {
                            Next::Spawn => continue,
                            Next::Terminate => return,
                        },
                        SessionEnd::Died(code) => {
                            if started.elapsed() >= self.cfg.healthy_after {
                                self.attempt = 0;
                            }
                            match code {
                                Some(c) => format!("el sidecar terminó (código {c})"),
                                None => "el sidecar terminó".to_string(),
                            }
                        }
                    }
                }
                Err(e) => {
                    tracing::error!(error = %e, "no se pudo lanzar el sidecar");
                    format!("no se pudo lanzar el sidecar: {e}")
                }
            };

            let delay = backoff_delay(
                self.attempt,
                self.cfg.base,
                self.cfg.max,
                rand::random::<f64>(),
            );
            self.attempt = self.attempt.saturating_add(1);
            tracing::warn!(%reason, ?delay, attempt = self.attempt, "reiniciando el sidecar");

            // Solo se avisa a la UI si el usuario esperaba estar conectado.
            if self.desired.is_some() {
                self.emit(SourceMessage::Status(StatusUpdate {
                    state: ConnectionState::Reconnecting,
                    detail: Some(reason),
                    attempt: Some(self.attempt),
                    retry_in_ms: Some(u64::try_from(delay.as_millis()).unwrap_or(u64::MAX)),
                }))
                .await;
            }
            if let Next::Terminate = self.wait(delay, &mut ctl).await {
                return;
            }
        }
    }

    /// Espera `delay` (sin proceso) atendiendo comandos.
    async fn wait(&mut self, delay: Duration, ctl: &mut mpsc::UnboundedReceiver<Control>) -> Next {
        let sleep = tokio::time::sleep(delay);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                () = &mut sleep => return Next::Spawn,
                c = ctl.recv() => match c {
                    None => return Next::Terminate,
                    Some(Control::Shutdown(ack)) => {
                        // No hay proceso que esperar.
                        if let Some(ack) = ack {
                            let _ = ack.send(());
                        }
                        return Next::Terminate;
                    }
                    Some(Control::Suspend(ack)) => {
                        let _ = ack.send(());
                        return self.suspended(ctl).await;
                    }
                    Some(Control::Resume) => {}
                    Some(Control::Connect(t)) => self.desired = Some(t),
                    Some(Control::Disconnect) => {
                        self.desired = None;
                        self.emit(SourceMessage::Status(StatusUpdate::new(ConnectionState::Disconnected))).await;
                    }
                },
            }
        }
    }

    /// Suspendido (sin proceso) hasta `Resume`; la conexión pedida se sigue actualizando.
    async fn suspended(&mut self, ctl: &mut mpsc::UnboundedReceiver<Control>) -> Next {
        tracing::info!("sidecar suspendido");
        loop {
            match ctl.recv().await {
                None => return Next::Terminate,
                Some(Control::Shutdown(ack)) => {
                    if let Some(ack) = ack {
                        let _ = ack.send(());
                    }
                    return Next::Terminate;
                }
                Some(Control::Resume) => {
                    tracing::info!("sidecar reanudado");
                    self.attempt = 0;
                    return Next::Spawn;
                }
                Some(Control::Suspend(ack)) => {
                    let _ = ack.send(());
                }
                Some(Control::Connect(t)) => self.desired = Some(t),
                Some(Control::Disconnect) => {
                    self.desired = None;
                    self.emit(SourceMessage::Status(StatusUpdate::new(ConnectionState::Disconnected))).await;
                }
            }
        }
    }

    async fn session(
        &mut self,
        mut proc: ProcessHandle,
        ctl: &mut mpsc::UnboundedReceiver<Control>,
    ) -> SessionEnd {
        let mut ready = false;
        loop {
            tokio::select! {
                c = ctl.recv() => match c {
                    None => {
                        stop_process(proc, STOP_GRACE).await;
                        return SessionEnd::Shutdown;
                    }
                    Some(Control::Shutdown(ack)) => {
                        stop_process(proc, STOP_GRACE).await;
                        if let Some(ack) = ack {
                            let _ = ack.send(());
                        }
                        return SessionEnd::Shutdown;
                    }
                    Some(Control::Suspend(ack)) => {
                        stop_process(proc, STOP_GRACE).await;
                        let _ = ack.send(());
                        // La conexión se cae mientras tanto: que la UI no siga viéndola como activa.
                        if self.desired.is_some() {
                            self.emit(SourceMessage::Status(StatusUpdate {
                                detail: Some("sidecar detenido para instalar una actualización".into()),
                                ..StatusUpdate::new(ConnectionState::Reconnecting)
                            }))
                            .await;
                        }
                        return SessionEnd::Suspended;
                    }
                    Some(Control::Resume) => {}
                    Some(Control::Connect(t)) => {
                        self.desired = Some(t);
                        if ready {
                            self.send_connect(&proc.stdin).await;
                        }
                    }
                    Some(Control::Disconnect) => {
                        self.desired = None;
                        if ready {
                            send_cmd(&proc.stdin, &SidecarCommand::Disconnect).await;
                        } else {
                            self.emit(SourceMessage::Status(StatusUpdate::new(ConnectionState::Disconnected))).await;
                        }
                    }
                },
                o = proc.output.recv() => match o {
                    Some(ProcessOutput::Stdout(line)) => self.on_line(&line, &proc.stdin, &mut ready).await,
                    Some(ProcessOutput::Stderr(line)) => tracing::debug!(target: "sidecar", "{line}"),
                    Some(ProcessOutput::Exited(code)) => return SessionEnd::Died(code),
                    None => return SessionEnd::Died(None),
                },
            }
        }
    }

    async fn on_line(&mut self, line: &str, stdin: &mpsc::Sender<String>, ready: &mut bool) {
        if line.trim().is_empty() {
            return;
        }
        match SidecarMessage::from_line(line) {
            Ok(SidecarMessage::Ready) => {
                *ready = true;
                self.send_connect(stdin).await;
            }
            Ok(SidecarMessage::Event { event }) => self.emit(SourceMessage::Event(event)).await,
            Ok(SidecarMessage::Status {
                state,
                detail,
                attempt,
                retry_in_ms,
            }) => {
                self.emit(SourceMessage::Status(StatusUpdate {
                    state,
                    detail,
                    attempt,
                    retry_in_ms,
                }))
                .await;
            }
            Ok(SidecarMessage::Viewers { count }) => self.emit(SourceMessage::Viewers(count)).await,
            Ok(SidecarMessage::Log { level, message }) => {
                match level {
                    LogLevel::Debug => tracing::debug!(target: "sidecar", "{message}"),
                    LogLevel::Info => tracing::info!(target: "sidecar", "{message}"),
                    LogLevel::Warn => tracing::warn!(target: "sidecar", "{message}"),
                    LogLevel::Error => tracing::error!(target: "sidecar", "{message}"),
                }
                self.emit(SourceMessage::Log { level, message }).await;
            }
            // Regla 5: una línea ilegible se registra y se sigue.
            Err(e) => {
                let snippet: String = line.chars().take(200).collect();
                tracing::warn!(error = %e, line = %snippet, "línea del sidecar no válida");
                self.emit(SourceMessage::Log {
                    level: LogLevel::Warn,
                    message: format!("línea del sidecar no válida: {e}"),
                })
                .await;
            }
        }
    }

    async fn send_connect(&self, stdin: &mpsc::Sender<String>) {
        if let Some(t) = &self.desired {
            send_cmd(
                stdin,
                &SidecarCommand::Connect { unique_id: t.unique_id.clone() },
            )
            .await;
        }
    }

    async fn emit(&self, msg: SourceMessage) {
        // Si nadie escucha, se descarta: la app se está cerrando.
        let _ = self.out.send(msg).await;
    }
}

/// Pide al proceso que cierre; si en `grace` no ha terminado, lo mata. Vuelve cuando el sistema confirma que el
/// proceso terminó (o tras [`KILL_WAIT`] si ni eso llega): a partir de ahí su ejecutable ya no está en uso.
async fn stop_process(mut proc: ProcessHandle, grace: Duration) {
    send_cmd(&proc.stdin, &SidecarCommand::Shutdown).await;
    if wait_exit(&mut proc.output, grace).await {
        return;
    }
    tracing::warn!(?grace, "el sidecar no cerró a tiempo; se mata el proceso");
    (proc.kill)();
    if !wait_exit(&mut proc.output, KILL_WAIT).await {
        tracing::warn!("no llegó la confirmación de que el sidecar terminó");
    }
}

/// Espera (como mucho `limit`) a que el proceso termine, descartando lo que escriba mientras tanto.
async fn wait_exit(output: &mut mpsc::Receiver<ProcessOutput>, limit: Duration) -> bool {
    let exited = async {
        loop {
            match output.recv().await {
                Some(ProcessOutput::Exited(_)) | None => return,
                Some(_) => {}
            }
        }
    };
    tokio::time::timeout(limit, exited).await.is_ok()
}

async fn send_cmd(stdin: &mpsc::Sender<String>, cmd: &SidecarCommand) {
    match cmd.to_line() {
        Ok(line) => {
            if stdin.send(line).await.is_err() {
                tracing::warn!("el sidecar ya no acepta comandos");
            }
        }
        Err(e) => tracing::error!(error = %e, "no se pudo serializar el comando"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::testing::sample_event;
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    /// Lado "proceso" de un sidecar simulado.
    struct FakeProc {
        stdout: mpsc::Sender<ProcessOutput>,
        stdin: mpsc::Receiver<String>,
        killed: Arc<AtomicBool>,
    }

    impl FakeProc {
        async fn say(&self, line: &str) {
            self.stdout
                .send(ProcessOutput::Stdout(line.to_string()))
                .await
                .expect("stdout");
        }
        async fn die(&self, code: i32) {
            self.stdout
                .send(ProcessOutput::Exited(Some(code)))
                .await
                .expect("exit");
        }
        async fn next_cmd(&mut self) -> String {
            self.stdin.recv().await.expect("comando")
        }
    }

    fn fake() -> (ProcessHandle, FakeProc) {
        let (otx, orx) = mpsc::channel(64);
        let (itx, irx) = mpsc::channel(64);
        let killed = Arc::new(AtomicBool::new(false));
        let k = killed.clone();
        (
            ProcessHandle {
                output: orx,
                stdin: itx,
                kill: Box::new(move || k.store(true, Ordering::SeqCst)),
            },
            FakeProc {
                stdout: otx,
                stdin: irx,
                killed,
            },
        )
    }

    struct FakeSpawner {
        queue: Arc<Mutex<VecDeque<Result<ProcessHandle>>>>,
        spawns: Arc<Mutex<u32>>,
    }

    impl Spawner for FakeSpawner {
        fn spawn(&self) -> Result<ProcessHandle> {
            *self.spawns.lock().expect("lock") += 1;
            self.queue
                .lock()
                .expect("lock")
                .pop_front()
                .unwrap_or_else(|| Err(AppError::Sidecar("sin más procesos".into())))
        }
    }

    struct Harness {
        source: Arc<SidecarSource>,
        out: mpsc::Receiver<SourceMessage>,
        spawns: Arc<Mutex<u32>>,
    }

    fn harness(procs: Vec<Result<ProcessHandle>>) -> Harness {
        let spawns = Arc::new(Mutex::new(0));
        let spawner = FakeSpawner {
            queue: Arc::new(Mutex::new(procs.into())),
            spawns: spawns.clone(),
        };
        let (tx, out) = mpsc::channel(64);
        Harness {
            source: Arc::new(SidecarSource::start(spawner, tx, RestartConfig::default())),
            out,
            spawns,
        }
    }

    fn target(user: &str) -> ConnectTarget {
        ConnectTarget::new(user)
    }

    const CONNECT_ANA: &str = "{\"cmd\":\"connect\",\"uniqueId\":\"ana\"}\n";

    #[test]
    fn backoff_grows_and_caps_at_max() {
        let b = |a, j| backoff_delay(a, Duration::from_secs(1), Duration::from_secs(60), j);
        assert_eq!(b(0, 1.0), Duration::from_secs(1));
        assert_eq!(b(0, 0.0), Duration::from_millis(500));
        assert_eq!(b(3, 1.0), Duration::from_secs(8));
        assert_eq!(b(10, 1.0), Duration::from_secs(60));
        assert_eq!(b(u32::MAX, 1.0), Duration::from_secs(60));
    }

    #[tokio::test(start_paused = true)]
    async fn connect_before_ready_is_sent_once_ready() {
        let (handle, mut p) = fake();
        let h = harness(vec![Ok(handle)]);
        h.source.connect(target("ana")).await.expect("connect");
        p.say(r#"{"kind":"ready"}"#).await;
        assert_eq!(p.next_cmd().await, CONNECT_ANA);
    }

    #[tokio::test(start_paused = true)]
    async fn connect_after_ready_is_sent_immediately() {
        let (handle, mut p) = fake();
        let h = harness(vec![Ok(handle)]);
        p.say(r#"{"kind":"ready"}"#).await;
        h.source.connect(target("ana")).await.expect("connect");
        assert_eq!(p.next_cmd().await, CONNECT_ANA);
    }

    #[tokio::test(start_paused = true)]
    async fn forwards_events_status_and_logs_in_order() {
        let (handle, p) = fake();
        let mut h = harness(vec![Ok(handle)]);
        let ev = serde_json::to_string(&SidecarMessage::Event {
            event: Box::new(sample_event("e1")),
        })
        .expect("json");
        p.say(&ev).await;
        p.say(r#"{"kind":"status","state":"connected"}"#).await;
        p.say(r#"{"kind":"log","level":"warn","message":"hola"}"#).await;

        assert!(matches!(h.out.recv().await, Some(SourceMessage::Event(e)) if e.id == "e1"));
        assert_eq!(
            h.out.recv().await,
            Some(SourceMessage::Status(StatusUpdate::new(ConnectionState::Connected)))
        );
        assert_eq!(
            h.out.recv().await,
            Some(SourceMessage::Log {
                level: LogLevel::Warn,
                message: "hola".into()
            })
        );
    }

    #[tokio::test(start_paused = true)]
    async fn forwards_viewer_counts() {
        let (handle, p) = fake();
        let mut h = harness(vec![Ok(handle)]);
        p.say(r#"{"kind":"viewers","count":321}"#).await;
        assert_eq!(h.out.recv().await, Some(SourceMessage::Viewers(321)));
    }

    #[tokio::test(start_paused = true)]
    async fn garbage_lines_are_logged_and_do_not_stop_the_supervisor() {
        let (handle, p) = fake();
        let mut h = harness(vec![Ok(handle)]);
        p.say("esto no es json").await;
        p.say(r#"{"kind":"nope"}"#).await;
        p.say(r#"{"kind":"status","state":"connected"}"#).await;
        assert!(matches!(
            h.out.recv().await,
            Some(SourceMessage::Log { level: LogLevel::Warn, .. })
        ));
        assert!(matches!(
            h.out.recv().await,
            Some(SourceMessage::Log { level: LogLevel::Warn, .. })
        ));
        assert!(matches!(h.out.recv().await, Some(SourceMessage::Status(_))));
    }

    #[tokio::test(start_paused = true)]
    async fn restarts_a_dead_sidecar_and_restores_the_connection() {
        let (h1, mut p1) = fake();
        let (h2, mut p2) = fake();
        let mut h = harness(vec![Ok(h1), Ok(h2)]);
        h.source.connect(target("ana")).await.expect("connect");
        p1.say(r#"{"kind":"ready"}"#).await;
        assert_eq!(p1.next_cmd().await, CONNECT_ANA);

        p1.die(1).await;
        match h.out.recv().await {
            Some(SourceMessage::Status(s)) => {
                assert_eq!(s.state, ConnectionState::Reconnecting);
                assert_eq!(s.attempt, Some(1));
                assert!(s.retry_in_ms.is_some());
                assert!(s.detail.expect("detail").contains("código 1"));
            }
            other => panic!("se esperaba Status, llegó {other:?}"),
        }

        // Tras el backoff aparece el segundo proceso y, al estar listo, se reconecta solo.
        p2.say(r#"{"kind":"ready"}"#).await;
        assert_eq!(p2.next_cmd().await, CONNECT_ANA);
        assert_eq!(*h.spawns.lock().expect("lock"), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn disconnect_clears_the_desired_connection() {
        let (h1, mut p1) = fake();
        let (h2, mut p2) = fake();
        let mut h = harness(vec![Ok(h1), Ok(h2)]);
        h.source.connect(target("ana")).await.expect("connect");
        p1.say(r#"{"kind":"ready"}"#).await;
        assert_eq!(p1.next_cmd().await, CONNECT_ANA);
        h.source.disconnect().await.expect("disconnect");
        assert_eq!(p1.next_cmd().await, "{\"cmd\":\"disconnect\"}\n");

        p1.die(1).await;
        p2.say(r#"{"kind":"ready"}"#).await;
        // No debe haber reconexión: el siguiente mensaje no puede ser un connect.
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(p2.stdin.try_recv().is_err());
        // Y la UI no ve "reconnecting" porque no se esperaba estar conectado.
        assert!(h.out.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn retries_with_growing_backoff_when_spawn_fails() {
        let (good, mut p) = fake();
        let h = harness(vec![
            Err(AppError::Sidecar("a".into())),
            Err(AppError::Sidecar("b".into())),
            Ok(good),
        ]);
        h.source.connect(target("ana")).await.expect("connect");
        p.say(r#"{"kind":"ready"}"#).await;
        assert_eq!(p.next_cmd().await, CONNECT_ANA);
        assert_eq!(*h.spawns.lock().expect("lock"), 3);
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_sends_the_command_and_kills_the_process() {
        let (handle, mut p) = fake();
        let h = harness(vec![Ok(handle)]);
        p.say(r#"{"kind":"ready"}"#).await;
        h.source.shutdown();
        assert_eq!(p.next_cmd().await, "{\"cmd\":\"shutdown\"}\n");
        // Primero tiene margen para cerrar solo; como no cierra, pasado ese margen se mata.
        tokio::time::sleep(STOP_GRACE / 2).await;
        assert!(!p.killed.load(Ordering::SeqCst), "no se mata antes de darle tiempo");
        tokio::time::sleep(STOP_GRACE).await;
        assert!(p.killed.load(Ordering::SeqCst));
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_and_wait_returns_once_the_process_has_exited_without_killing_it() {
        let (handle, mut p) = fake();
        let h = harness(vec![Ok(handle)]);
        p.say(r#"{"kind":"ready"}"#).await;
        let source = Arc::clone(&h.source);
        let waiting = tokio::spawn(async move { source.shutdown_and_wait(Duration::from_secs(10)).await });
        assert_eq!(p.next_cmd().await, "{\"cmd\":\"shutdown\"}\n");
        assert!(!waiting.is_finished(), "no vuelve mientras el proceso sigue vivo");
        p.die(0).await;
        assert!(waiting.await.expect("tarea"));
        assert!(!p.killed.load(Ordering::SeqCst), "cerró solo: no hacía falta matarlo");
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_and_wait_kills_a_process_that_does_not_close() {
        let (handle, mut p) = fake();
        let h = harness(vec![Ok(handle)]);
        p.say(r#"{"kind":"ready"}"#).await;
        // Nunca confirma la salida: se mata tras el margen y se vuelve tras la espera de la confirmación.
        assert!(h.source.shutdown_and_wait(Duration::from_secs(10)).await);
        assert_eq!(p.next_cmd().await, "{\"cmd\":\"shutdown\"}\n");
        assert!(p.killed.load(Ordering::SeqCst));
        // Y el supervisor terminó: ya no acepta conexiones.
        assert!(h.source.connect(target("ana")).await.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn suspend_stops_the_process_and_resume_restores_the_connection() {
        let (h1, mut p1) = fake();
        let (h2, mut p2) = fake();
        let mut h = harness(vec![Ok(h1), Ok(h2)]);
        h.source.connect(target("ana")).await.expect("connect");
        p1.say(r#"{"kind":"ready"}"#).await;
        assert_eq!(p1.next_cmd().await, CONNECT_ANA);

        let source = Arc::clone(&h.source);
        let waiting = tokio::spawn(async move { source.suspend(Duration::from_secs(10)).await });
        assert_eq!(p1.next_cmd().await, "{\"cmd\":\"shutdown\"}\n");
        p1.die(0).await;
        assert!(waiting.await.expect("tarea"), "vuelve cuando el proceso ya no existe");
        match h.out.recv().await {
            Some(SourceMessage::Status(s)) => assert_eq!(s.state, ConnectionState::Reconnecting),
            other => panic!("se esperaba Status, llegó {other:?}"),
        }

        // Suspendido: no se relanza solo, por mucho que pase el tiempo.
        tokio::time::sleep(Duration::from_secs(120)).await;
        assert_eq!(*h.spawns.lock().expect("lock"), 1);

        h.source.resume();
        p2.say(r#"{"kind":"ready"}"#).await;
        assert_eq!(p2.next_cmd().await, CONNECT_ANA, "se restaura la conexión que había");
        assert_eq!(*h.spawns.lock().expect("lock"), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn suspend_without_a_running_process_answers_at_once_and_resume_without_suspend_does_nothing() {
        let (good, mut p) = fake();
        // El primer lanzamiento falla: el supervisor queda esperando para reintentar, sin proceso.
        let h = harness(vec![Err(AppError::Sidecar("a".into())), Ok(good)]);
        tokio::task::yield_now().await;
        assert!(h.source.suspend(Duration::from_millis(1)).await);
        tokio::time::sleep(Duration::from_secs(120)).await;
        assert_eq!(*h.spawns.lock().expect("lock"), 1, "suspendido no reintenta");
        h.source.resume();
        p.say(r#"{"kind":"ready"}"#).await;
        h.source.connect(target("ana")).await.expect("connect");
        assert_eq!(p.next_cmd().await, CONNECT_ANA);
        // Reanudar sin estar suspendido no cambia nada.
        h.source.resume();
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(*h.spawns.lock().expect("lock"), 2);
        assert!(!p.killed.load(Ordering::SeqCst));
    }
}
