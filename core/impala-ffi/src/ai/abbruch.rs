//! Abbrechbares Netz für KI-Läufe. [`UreqClient`] blockiert beim Lesen; nach einem Verbindungsabriss
//! (Mobilfunk) kämen nie wieder Daten, und „Stopp“ wirkte erst mit dem nächsten Stück. Die Anfrage läuft
//! deshalb auf einem eigenen Thread, der Lauf wartet nur auf dessen Meldungen.

use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use impala_ai::chat::Sleeper;

use super::*;

/// So oft wird während des Wartens auf „Stopp“ geschaut.
const POLL: Duration = Duration::from_millis(100);
/// So lange darf der Anbieter schweigen, bevor die Anfrage als abgerissen gilt.
const IDLE: Duration = Duration::from_secs(120);
/// Grenze für den Netz-Thread selbst, damit eine tote Verbindung ihn nicht für immer festhält.
const MAX_BODY: Duration = Duration::from_secs(30 * 60);

pub(super) fn client() -> UreqClient {
    UreqClient::with_body_timeout(Duration::from_secs(60), MAX_BODY)
}

/// Wartezeit zwischen Versuchen, die mit dem Abbruch endet.
pub(super) fn sleeper(cancel: CancelToken) -> Sleeper {
    Box::new(move |ms| {
        let cancel = cancel.clone();
        Box::pin(async move {
            let end = Instant::now() + Duration::from_millis(ms);
            while let Some(left) = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
                if cancel.is_cancelled() {
                    return;
                }
                thread::sleep(left.min(POLL));
            }
        })
    })
}

enum Signal {
    Chunk(Vec<u8>),
    End(Result<Response, NetError>),
}

impl HttpClient for HttpHandle {
    async fn send(&self, req: &Request) -> Result<Response, NetError> {
        let mut body = Vec::new();
        let mut on = |chunk: &[u8]| {
            body.extend_from_slice(chunk);
            true
        };
        let mut res = HttpClient::send_streaming(self, req, &mut on).await?;
        res.body = body;
        Ok(res)
    }

    async fn send_streaming(
        &self,
        req: &Request,
        on_chunk: &mut dyn FnMut(&[u8]) -> bool,
    ) -> Result<Response, NetError> {
        if self.cancel.is_cancelled() {
            return Err(NetError::Aborted);
        }
        let (tx, rx) = channel();
        let (http, req) = (self.http.clone(), req.clone());
        thread::Builder::new()
            .name("impala-ai-netz".into())
            .spawn(move || {
                // Ist der Lauf vorbei, schlägt das Melden fehl und die Verbindung wird geschlossen.
                let mut on = |chunk: &[u8]| tx.send(Signal::Chunk(chunk.to_vec())).is_ok();
                let end = block_on(http.send_streaming(&req, &mut on));
                let _ = tx.send(Signal::End(end));
            })
            .map_err(|e| NetError::Other(e.to_string()))?;
        let mut last = Instant::now();
        loop {
            match rx.recv_timeout(POLL) {
                Ok(Signal::Chunk(chunk)) => {
                    last = Instant::now();
                    if !on_chunk(&chunk) {
                        return Err(NetError::Aborted);
                    }
                }
                Ok(Signal::End(end)) => return end,
                Err(RecvTimeoutError::Timeout) if last.elapsed() >= IDLE => return Err(NetError::Timeout),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(NetError::Other("Die KI-Anfrage ist abgebrochen.".into()));
                }
            }
            if self.cancel.is_cancelled() {
                return Err(NetError::Aborted);
            }
        }
    }
}
