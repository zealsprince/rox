use gpui::App;
use serde_json::{Value, json};

use rox_ipc::{Request, RpcError};

pub fn request(request: Request, cx: &mut App) {
    let (_, params, responder) = request.into_parts();

    if params.get("refresh").and_then(Value::as_bool) == Some(true) {
        let refreshing = crate::addons::refresh(cx);
        cx.spawn(async move |_| {
            let mut refreshed = refreshing.await;

            // Every listing failed: the first one's reason.
            if refreshed.fetched == 0 && !refreshed.missed.is_empty() {
                let missed = refreshed.missed.remove(0);
                return responder.respond(Err(RpcError::app(missed.problem)));
            }

            let missed: Vec<&str> = refreshed
                .missed
                .iter()
                .map(|missed| missed.origin.host())
                .collect();
            let fresh = refreshed
                .kept
                .iter()
                .filter(|kept| !missed.contains(&kept.origin.host()));

            let mut packages = Vec::new();
            let mut dropped = Vec::new();
            for kept in fresh {
                packages.extend(kept.index.packages.iter().map(|summary| {
                    json!({
                        "id": summary.id,
                        "kind": summary.kind,
                        "sha256": summary.latest.sha256,
                        "listing": kept.origin.host(),
                    })
                }));
                dropped.extend(kept.index.dropped.iter().cloned());
            }

            responder.respond(Ok(json!({
                "packages": packages,
                "dropped": dropped,
                "missed": missed,
            })));
        })
        .detach();
        return;
    }

    if let Some(id) = params.get("install").and_then(Value::as_str) {
        let installing = crate::addons::install(id, None, cx);
        cx.spawn(async move |_| {
            let answer = installing
                .await
                .map_err(|e| e.to_string())
                .and_then(|installed| serde_json::to_value(installed).map_err(|e| e.to_string()));
            responder.respond(answer.map_err(RpcError::app));
        })
        .detach();
        return;
    }

    if params.get("updates").and_then(Value::as_bool) == Some(true) {
        cx.background_executor()
            .spawn(async move {
                let updates: Vec<Value> = crate::addons::updates()
                    .iter()
                    .map(|(_, summary)| {
                        json!({
                            "id": summary.id,
                            "sha256": summary.latest.sha256,
                        })
                    })
                    .collect();
                responder.respond(Ok(json!({ "updates": updates })));
            })
            .detach();
        return;
    }

    if params.get("chip").and_then(Value::as_bool) == Some(true) {
        return responder.respond(Ok(json!({ "chip": crate::addons::chip_count() })));
    }

    if params.get("cancel").and_then(Value::as_bool) == Some(true) {
        let id = crate::addons::running(cx).map(|(id, _)| id);
        crate::addons::cancel(cx);
        return responder.respond(Ok(json!({ "cancelled": id })));
    }

    responder.respond(Err(RpcError::invalid_params(
        "takes {\"refresh\": true}, {\"install\": \"<id>\"}, {\"updates\": true}, {\"chip\": true} or {\"cancel\": true}",
    )));
}
