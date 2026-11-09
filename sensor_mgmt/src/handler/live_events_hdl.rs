use crate::authentication::{jwt_auth, token_cache};
use crate::database::sensor_events_db::get_sensor_event_history;
use crate::features::user_sens_perm::UserSensorPerm;
use crate::handler::policy;
use crate::state::AppState;
use actix_web::web;
use actix_web::{web::Data, Error, HttpRequest, HttpResponse};
use actix_ws::{AggregatedMessage, CloseCode, CloseReason, ProtocolError};
use futures_util::StreamExt as _;
use log::error;
use serde::Deserialize;
use sqlx::postgres::PgListener;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tokio::time::interval;
use uuid::Uuid;

/* ------------------------------------------------ WS Open Request handler ------------------------------------------------------------ */

// https://github.com/actix/examples/blob/master/websockets/chat-actorless/src/main.rs

/// Handler that opens a WebSocket connection to which all Events will be relayed
/// User must be logged in, subscribing on a sensor requires read permission on it.
///
/// Close codes sent to the client:
/// - 1008 (Policy): not logged in, or the token became invalid while connected. Reconnecting won't help.
/// - 1011 (Error): server side failure (event listener). The client may reconnect.
/// - 1002 (Protocol) / 1009 (Size): invalid or too large frames from the client.
pub async fn stream_handler(
    req: HttpRequest,
    stream: web::Payload,
    data: Data<AppState>,
    jwt: Result<jwt_auth::JwtMiddleware, Error>,
) -> Result<HttpResponse, Error> {
    // An invalid or expired token already fails the extractor, it is handled like a missing one
    let (user_id, token_id) = match jwt {
        Ok(jwt_auth::JwtMiddleware {
            user_id: Some(user_id),
            token_id: Some(token_id),
        }) => (user_id, token_id),
        _ => return close_unauthorized(&req, stream),
    };

    if policy::require_login(Some(user_id), &data).await.is_err() {
        return close_unauthorized(&req, stream);
    }

    let (res, session, stream) = actix_ws::handle(&req, stream)?;

    tokio::task::spawn_local(ws_handler(session, stream, data, user_id, token_id));

    Ok(res)
}

/// Browsers hide the status of a failed handshake, so a 401 can't be told apart from an unreachable server.
/// Instead, the connection is opened and closed right away, with a close code (1008) the client can read.
fn close_unauthorized(req: &HttpRequest, stream: web::Payload) -> Result<HttpResponse, Error> {
    let (res, session, msg_stream) = actix_ws::handle(req, stream)?;

    tokio::task::spawn_local(async move {
        let _ = session.close(Some(unauthorized())).await;
        drop(msg_stream);
    });

    Ok(res)
}

fn unauthorized() -> CloseReason {
    (CloseCode::Policy, "unauthorized").into()
}

fn listener_failed() -> CloseReason {
    (CloseCode::Error, "event listener failed").into()
}

/// How often heartbeat pings are sent, the token is checked as well
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
/// How long before lack of client response causes a timeout
const CLIENT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Deserialize)]
struct SocketMessage {
    sensor: Uuid,
}

/// Why the connection has to end
enum WsError {
    /// Sending failed, the client is gone and nothing can be sent anymore
    ClientGone,
    /// The connection is closed with this reason
    Close(CloseReason),
}

/* ------------------------------------------------ WS handler ------------------------------------------------------------ */

/// Function for general ws message handling
async fn ws_handler(
    mut session: actix_ws::Session,
    msg_stream: actix_ws::MessageStream,
    state: Data<AppState>,
    user_id: Uuid,
    token_id: Uuid,
) {
    log::debug!("[WS] connected");

    let mut subs: HashSet<Uuid> = HashSet::new();

    let mut msg_stream = msg_stream
        .max_frame_size(128 * 1024)
        .aggregate_continuations()
        .max_continuation_size(2 * 1024 * 1024);

    // Open a listener on the DB to receive all log_events
    let mut listener = match PgListener::connect_with(&state.db).await {
        Ok(listener) => listener,
        Err(err) => {
            error!("[WS] PgListener::connect_with failed with: {}", err);
            let _ = session
                .close(Some((CloseCode::Error, "event listener unavailable").into()))
                .await;
            return;
        }
    };

    // Connection keep alive
    let mut last_heartbeat = Instant::now();
    let mut interval = interval(HEARTBEAT_INTERVAL);

    // loop to recv/send on the websocket
    let result: Result<(), WsError> = 'ws: loop {
        tokio::select! {
            msg = msg_stream.next() => {
                let msg = match msg {
                    Some(Ok(msg)) => msg,
                    Some(Err(err)) => break 'ws Err(protocol_error(err)),
                    // Stream ended without a close frame
                    None => break 'ws Err(WsError::ClientGone),
                };

                match msg {
                    AggregatedMessage::Ping(bytes) => {
                        last_heartbeat = Instant::now();
                        if session.pong(&bytes).await.is_err() {
                            break 'ws Err(WsError::ClientGone);
                        }
                    }
                    AggregatedMessage::Pong(_) => {
                        last_heartbeat = Instant::now();
                    }

                    AggregatedMessage::Text(text) => {
                        if let Err(err) = toggle_subscription(&text, &mut subs, &mut listener, &mut session, &state, user_id).await {
                            break 'ws Err(err);
                        }
                    }

                    AggregatedMessage::Binary(_bin) => {
                        log::warn!("[WS] unexpected binary message");
                    }

                    // Answered with the same reason below
                    AggregatedMessage::Close(reason) => break 'ws match reason {
                        Some(reason) => Err(WsError::Close(reason)),
                        None => Ok(()),
                    },
                }
            }

            event = listener.recv() => {
                match event {
                    Ok(not) => {
                        if session.text(not.payload()).await.is_err() {
                            break 'ws Err(WsError::ClientGone);
                        }
                    },
                    Err(err) => {
                        // recv() already tried to reconnect, so the client has to open a new connection
                        error!("[WS] listener.recv(): {:?}", err);
                        break 'ws Err(WsError::Close(listener_failed()));
                    },
                }
            }

            _ = interval.tick() => {
                if Instant::now().duration_since(last_heartbeat) > CLIENT_TIMEOUT {
                    log::debug!("[WS] client timed out");
                    break 'ws Err(WsError::ClientGone);
                }
                // Logged out or expired while connected
                if !token_cache::is_token_valid(token_id) {
                    break 'ws Err(WsError::Close(unauthorized()));
                }
                if session.ping(b"").await.is_err() {
                    break 'ws Err(WsError::ClientGone);
                }
            }
        }
    };

    // attempt to close connection gracefully
    match result {
        Ok(()) => {
            let _ = session.close(None).await;
        }
        Err(WsError::Close(reason)) => {
            log::debug!("[WS] closing with {:?}", reason);
            let _ = session.close(Some(reason)).await;
        }
        Err(WsError::ClientGone) => {}
    }

    log::debug!("[WS] disconnected");
}

/// Maps an invalid frame from the client to the close reason
fn protocol_error(err: ProtocolError) -> WsError {
    match err {
        ProtocolError::Overflow => WsError::Close((CloseCode::Size, "message too large").into()),
        ProtocolError::Io(err) => {
            log::debug!("[WS] connection error: {}", err);
            WsError::ClientGone
        }
        err => {
            log::warn!("[WS] protocol error: {}", err);
            WsError::Close((CloseCode::Protocol, err.to_string()).into())
        }
    }
}

/// Handles a {"sensor": "<id>"} message: subscribes to the sensor, or unsubscribes if already subscribed.
///
/// Invalid messages and sensors without read permission are ignored, the protocol has no error messages
/// (clients treat every message as an event). Failures of the listener end the connection, its subscriptions are
/// unknown then.
async fn toggle_subscription(
    text: &str,
    subs: &mut HashSet<Uuid>,
    listener: &mut PgListener,
    session: &mut actix_ws::Session,
    state: &AppState,
    user_id: Uuid,
) -> Result<(), WsError> {
    let msg = match serde_json::from_str::<SocketMessage>(text) {
        Ok(msg) => msg,
        Err(err) => {
            log::warn!("[WS] invalid message: {}", err);
            return Ok(());
        }
    };

    let channel = format!("sensor/{}", msg.sensor);

    // Check if we are already subscribed on the sensor channel
    if subs.contains(&msg.sensor) {
        // Unsubscribing needs no permission check
        if let Err(err) = listener.unlisten(&channel).await {
            error!("[WS] unlisten on {} failed with: {}", channel, err);
            return Err(WsError::Close(listener_failed()));
        }

        subs.remove(&msg.sensor);
        log::info!("Subs updated {:?}", subs);
        return Ok(());
    }

    // check sensor permissions
    let perm_check = policy::require_sensor_permission(Some(user_id), msg.sensor, UserSensorPerm::Read, state).await;
    if perm_check.is_err() {
        log::debug!("[WS] no read permission on {}", msg.sensor);
        return Ok(());
    }

    // Listen to sensor channel
    if let Err(err) = listener.listen(&channel).await {
        error!("[WS] listen on {} failed with: {}", channel, err);
        return Err(WsError::Close(listener_failed()));
    }

    subs.insert(msg.sensor);
    log::info!("Subs updated {:?}", subs);

    // Gather historical data and send it as well. Live events keep coming without it.
    match get_sensor_event_history(10, state.db.clone(), msg.sensor).await {
        Ok(past_events) => {
            for event in past_events {
                if session.text(event.data.to_string()).await.is_err() {
                    return Err(WsError::ClientGone);
                }
            }
        }
        Err(err) => error!("[WS] get_sensor_event_history failed with: {}", err),
    }

    Ok(())
}
