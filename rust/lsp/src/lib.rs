//! Klien LSP (JSON-RPC 2.0). M0: tipe pesan & konstruktor request;
//! M3 akan menambah transport stdio/loopback dan method `initialize`,
//! `didOpen`, `completion`, `diagnostics`.

use serde::{Deserialize, Serialize};

use rustpe_common::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: String,
    pub id: u64,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notification {
    pub jsonrpc: String,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<serde_json::Value>,
}

pub fn request(id: u64, method: impl Into<String>, params: Option<serde_json::Value>) -> Request {
    Request {
        jsonrpc: "2.0".into(),
        id,
        method: method.into(),
        params,
    }
}

pub fn notification(method: impl Into<String>, params: Option<serde_json::Value>) -> Notification {
    Notification {
        jsonrpc: "2.0".into(),
        method: method.into(),
        params,
    }
}

pub fn encode<T: Serialize>(value: &T) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialize_request_wire_format() {
        let req = request(1, "initialize", Some(serde_json::json!({ "processId": null })));
        assert_eq!(
            encode(&req).unwrap(),
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"processId":null}}"#
        );
    }
}
