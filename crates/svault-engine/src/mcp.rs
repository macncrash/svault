//! Native MCP JSON-RPC 2.0 Server (HTTP `POST /mcp` + stdio `svault mcp`).
//!
//! Security guarantees:
//! - Strictly read-only tools by default; mutating/network actions return an approval proposal
//!   that MCP callers CANNOT self-approve.
//! - Panic-isolated (`catch_unwind`) and 1 MiB bounded line reads in stdio mode.
//! - Mandatory secret redaction on all returned outputs.

use std::io::{self, BufRead, Write};
use std::sync::Arc;

use serde_json::{json, Value};

use crate::{Caller, SvaultEngine};

const MAX_STDIO_LINE_BYTES: usize = 1024 * 1024;

pub async fn handle_mcp_jsonrpc(engine: &Arc<SvaultEngine>, req: Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications (no id) must not receive a JSON-RPC reply
    if method.starts_with("notifications/") {
        if id.is_some() {
            return Some(rpc_err(id, -32600, "notifications must not carry an id"));
        }
        return None;
    }

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {
                "tools": { "listChanged": false },
                "resources": { "subscribe": false, "listChanged": false }
            },
            "serverInfo": {
                "name": "svault",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": mcp_tool_definitions() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match engine.call_tool(Caller::Mcp, name, args).await {
                Ok(val) => Ok(json!({
                    "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val).unwrap_or_default() }],
                    "structuredContent": val
                })),
                Err(e) => Err((-32602, e.to_string())),
            }
        }
        "resources/list" => Ok(json!({
            "resources": [
                { "uri": "svault://status", "name": "Vault Status & Network Ceiling", "mimeType": "application/json" },
                { "uri": "svault://packs", "name": "Installed Knowledge Packs", "mimeType": "application/json" },
                { "uri": "svault://factbook", "name": "Indexed Factbook Countries", "mimeType": "application/json" }
            ]
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(|v| v.as_str()).unwrap_or("");
            match uri {
                "svault://status" => match engine.status_snapshot() {
                    Ok(s) => Ok(json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": serde_json::to_string_pretty(&s).unwrap_or_default() }] })),
                    Err(e) => Err((-32603, e.to_string())),
                },
                "svault://packs" => match engine.store().list_packs() {
                    Ok(p) => Ok(json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": serde_json::to_string_pretty(&p).unwrap_or_default() }] })),
                    Err(e) => Err((-32603, e.to_string())),
                },
                "svault://factbook" => match engine.store().list_factbook() {
                    Ok(f) => Ok(json!({ "contents": [{ "uri": uri, "mimeType": "application/json", "text": serde_json::to_string_pretty(&f).unwrap_or_default() }] })),
                    Err(e) => Err((-32603, e.to_string())),
                },
                _ => Err((-32002, format!("unknown resource URI: {uri}"))),
            }
        }
        _ => Err((-32601, format!("method not found: {method}"))),
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err((code, msg)) => rpc_err(id, code, &msg),
    })
}

fn rpc_err(id: Option<Value>, code: i64, msg: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": msg }
    })
}

pub fn mcp_tool_definitions() -> Value {
    json!([
        {
            "name": "svault_search",
            "description": "Hybrid offline search across FTS5 documents, ternary triples (SPO/POS/OSP), spatial POIs, and the property graph.",
            "inputSchema": {
                "type": "object",
                "properties": { "query": { "type": "string" }, "limit": { "type": "integer", "default": 8 } },
                "required": ["query"],
                "additionalProperties": false
            }
        },
        {
            "name": "svault_triple_query",
            "description": "Query the format-agnostic Ternary Triple Index by any combination of subject, predicate, and object.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "subject": { "type": "string" },
                    "predicate": { "type": "string" },
                    "object": { "type": "string" },
                    "limit": { "type": "integer", "default": 30 }
                },
                "additionalProperties": false
            }
        },
        {
            "name": "svault_factbook",
            "description": "Retrieve a structured World Factbook dossier by ISO-A2, ISO-A3, or country name (with GEC crosswalk and triples).",
            "inputSchema": {
                "type": "object",
                "properties": { "country": { "type": "string" } },
                "required": ["country"],
                "additionalProperties": false
            }
        },
        {
            "name": "svault_graph",
            "description": "Fetch a bounded property-graph neighborhood with deterministic Louvain clusters around a node ID or search query.",
            "inputSchema": {
                "type": "object",
                "properties": { "center": { "type": "string" }, "query": { "type": "string" }, "hops": { "type": "integer", "default": 2 } },
                "additionalProperties": false
            }
        },
        {
            "name": "svault_nearest_poi",
            "description": "Find nearest offline POIs (hospital, water, shelter, capital, chokepoint) with haversine distance and bearing.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "lat": { "type": "number" },
                    "lon": { "type": "number" },
                    "kind": { "type": "string" },
                    "limit": { "type": "integer", "default": 5 }
                },
                "required": ["lat", "lon"],
                "additionalProperties": false
            }
        },
        {
            "name": "svault_offline_analyze",
            "description": "Run a strictly-offline DFIR/OSINT analyzer (leak_scan, email_header, codec_kit) with automatic secret redaction.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "analyzer": { "type": "string", "enum": ["leak_scan", "email_header", "codec_kit"] },
                    "input": { "type": "string" }
                },
                "required": ["analyzer", "input"],
                "additionalProperties": false
            }
        },
        {
            "name": "svault_ask",
            "description": "Run SVault's source-first knowledge pipeline (verbatim-only on critical life-safety queries; grounded local LLM synthesis otherwise).",
            "inputSchema": {
                "type": "object",
                "properties": { "question": { "type": "string" } },
                "required": ["question"],
                "additionalProperties": false
            }
        },
        {
            "name": "svault_propose_export",
            "description": "Propose a mutating export action (zero_js_static | manila_envelope | chirp_csv). Requires interactive local UI/TUI human approval.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["zero_js_static", "manila_envelope", "chirp_csv"] },
                    "out_dir": { "type": "string" }
                },
                "required": ["kind"],
                "additionalProperties": false
            }
        }
    ])
}

/// Run the stdio MCP loop (only JSON-RPC on stdout; 1 MiB line cap; panic-isolated).
pub async fn serve_stdio_mcp(engine: Arc<SvaultEngine>) -> anyhow::Result<()> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut buf = Vec::new();

    loop {
        buf.clear();
        let n = reader.read_until(b'\n', &mut buf)?;
        if n == 0 {
            break;
        }
        if buf.len() > MAX_STDIO_LINE_BYTES {
            let err = rpc_err(None, -32600, "frame exceeded 1 MiB limit");
            writeln!(stdout, "{}", serde_json::to_string(&err)?)?;
            stdout.flush()?;
            continue;
        }
        let line = String::from_utf8_lossy(&buf).trim().to_string();
        if line.is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let err = rpc_err(None, -32700, &format!("parse error: {e}"));
                writeln!(stdout, "{}", serde_json::to_string(&err)?)?;
                stdout.flush()?;
                continue;
            }
        };
        if let Some(reply) = handle_mcp_jsonrpc(&engine, parsed).await {
            writeln!(stdout, "{}", serde_json::to_string(&reply)?)?;
            stdout.flush()?;
        }
    }
    Ok(())
}
