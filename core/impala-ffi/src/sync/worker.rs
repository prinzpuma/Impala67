//! Sync-Thread: führt die Befehle der Plattform nacheinander aus und veröffentlicht den Stand.

use super::*;

// ---------------------------------------------------------------------------
// Sync-Thread

pub(super) type Reply<T> = Sender<Result<T, SyncError>>;

pub(crate) enum Cmd {
    Sync(bool, Reply<PassReport>),
    Compact(bool, Reply<CompactReport>),
    Reset(Reply<()>),
    /// Alle Pakete der Generation noch einmal abrufen ([`CloudSync::refetch_all`]).
    Refetch(Reply<PassReport>),
    /// WebSocket-Nachricht; ohne Antwortkanal nur den Zustand nachziehen.
    Message(String, Option<Reply<WsAction>>),
    /// Ein gerade gespeichertes lokales Event.
    Local(Value),
}

/// Was der Thread nach jedem Schritt veröffentlicht.
pub(super) struct Published {
    pub(super) busy: AtomicBool,
    pub(super) status: Mutex<SyncStatus>,
    pub(super) conflicts: Mutex<usize>,
}

pub(super) fn run<H: HttpClient>(
    mut client: SyncClient<H, SyncAdapter<CoreHandle>>,
    rx: Receiver<Cmd>,
    out: Arc<Published>,
    listener: Option<Arc<dyn SyncListener>>,
) {
    let publish = |client: &mut SyncClient<H, SyncAdapter<CoreHandle>>| {
        *out.status.lock().unwrap_or_else(|e| e.into_inner()) = status(client.state(), client.usage());
        // Dazuzählen: Eine Server-Nachricht direkt nach dem Durchgang setzte die Zahl sonst auf 0,
        // bevor die App sie abholt.
        *out.conflicts.lock().unwrap_or_else(|e| e.into_inner()) += client.store_mut().take_conflicts();
    };
    // Ein Durchgang zur Zeit; `stop()` gilt nur für den laufenden.
    let stop = client.stop_flag();
    for cmd in rx {
        match cmd {
            Cmd::Sync(force_all, reply) => {
                stop.store(false, Ordering::Relaxed);
                let r = block_on(client.sync(force_all));
                // Vor dem Freigeben des Aufrufers sortiert nachladen (auch bei Teil-Import vor Fehler).
                // Verdichtet wird nicht hier, sondern mit dem Checkpoint beim Wechsel in den
                // Hintergrund ([`ImpalaCore::save_checkpoint`]): Unter der Kern-Sperre hielt das
                // die Oberfläche bis 0,8 s an.
                settle_remote(&client.store_mut().handle().0);
                publish(&mut client);
                out.busy.store(false, Ordering::Release);
                let _ = reply.send(r);
            }
            Cmd::Compact(bypass, reply) => {
                stop.store(false, Ordering::Relaxed);
                let r = block_on(client.compact_cloud(bypass));
                settle_remote(&client.store_mut().handle().0);
                publish(&mut client);
                out.busy.store(false, Ordering::Release);
                let _ = reply.send(r);
            }
            Cmd::Refetch(reply) => {
                stop.store(false, Ordering::Relaxed);
                let r = block_on(client.refetch_all());
                settle_remote(&client.store_mut().handle().0);
                publish(&mut client);
                out.busy.store(false, Ordering::Release);
                let _ = reply.send(r);
            }
            Cmd::Reset(reply) => {
                stop.store(false, Ordering::Relaxed);
                let r = block_on(client.reset_cloud());
                settle_remote(&client.store_mut().handle().0);
                publish(&mut client);
                out.busy.store(false, Ordering::Release);
                let _ = reply.send(r);
            }
            Cmd::Message(text, reply) => {
                let r = block_on(client.handle_server_message(&text));
                settle_remote(&client.store_mut().handle().0);
                publish(&mut client);
                if let Some(reply) = reply {
                    let _ = reply.send(r);
                }
            }
            Cmd::Local(ev) => {
                if client.note_local_event(&ev)
                    && let Some(l) = &listener
                {
                    l.on_sync_needed();
                }
            }
        }
    }
}
