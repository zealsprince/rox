use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Bumped only for breaking changes; additions don't move it.
pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Deserialize)]
pub(crate) struct RequestFrame {
    #[serde(default)]
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Serialize)]
pub(crate) struct ResponseFrame {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl ResponseFrame {
    pub fn result(id: Value, result: Value) -> Self {
        ResponseFrame {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn error(id: Value, error: RpcError) -> Self {
        ResponseFrame {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(error),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct EventFrame<'a> {
    pub jsonrpc: &'static str,
    pub method: &'a str,
    pub params: &'a Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    pub fn parse_error(detail: impl std::fmt::Display) -> Self {
        RpcError {
            code: -32700,
            message: format!("parse error: {detail}"),
        }
    }

    pub fn invalid_request(detail: impl std::fmt::Display) -> Self {
        RpcError {
            code: -32600,
            message: format!("invalid request: {detail}"),
        }
    }

    pub fn method_not_found(method: &str) -> Self {
        RpcError {
            code: -32601,
            message: format!("method not found: {method}"),
        }
    }

    pub fn invalid_params(detail: impl std::fmt::Display) -> Self {
        RpcError {
            code: -32602,
            message: format!("invalid params: {detail}"),
        }
    }

    pub fn app(detail: impl std::fmt::Display) -> Self {
        RpcError {
            code: -32000,
            message: detail.to_string(),
        }
    }

    pub fn handshake_required() -> Self {
        RpcError {
            code: -32001,
            message: "handshake required: call hello first".into(),
        }
    }

    pub fn unsupported_protocol(asked: Value) -> Self {
        RpcError {
            code: -32002,
            message: format!("unsupported protocol {asked}: this rox speaks {PROTOCOL_VERSION}"),
        }
    }

    pub fn timeout() -> Self {
        RpcError {
            code: -32003,
            message: "no answer from the app in time".into(),
        }
    }

    pub fn transport(detail: impl std::fmt::Display) -> Self {
        RpcError {
            code: -32004,
            message: detail.to_string(),
        }
    }

    pub fn is_transport(&self) -> bool {
        self.code == -32004
    }

    /// A release build of rox answers a debug method that acts as an unknown one.
    pub fn debug_only(&self, method: &str) -> Option<String> {
        (self.code == -32601 && method.starts_with("debug.")).then(|| {
            format!(
                "this rox doesn't answer {method}: the debug methods that drive the UI or change \
                 state are only in debug builds"
            )
        })
    }
}

impl std::fmt::Display for RpcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for RpcError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unknown_debug_method_reads_as_debug_only() {
        let unknown = RpcError::method_not_found("debug.click");
        let said = unknown.debug_only("debug.click").expect("explained");
        assert!(said.contains("debug.click") && said.contains("debug builds"));

        assert!(
            RpcError::method_not_found("library.nothing")
                .debug_only("library.nothing")
                .is_none()
        );
        assert!(
            RpcError::app("no window open")
                .debug_only("debug.click")
                .is_none(),
            "a debug build's own refusal passes through"
        );
    }
}
