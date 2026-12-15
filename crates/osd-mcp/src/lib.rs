use anyhow::{anyhow, Result};
use osd_core::{McpServerEntry, McpToolInfo};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use uuid::Uuid;

/// Estimate prompt token overhead of a list of MCP tools (~4 chars per token).
pub fn estimate_tool_tokens(tools: &[McpToolInfo]) -> usize {
    tools
        .iter()
        .map(|t| {
            let s = serde_json::to_string(t).unwrap_or_default();
            (s.len() / 4).max(20)
        })
        .sum()
}

/// Parse standard `mcp.json` (compatible with Antigravity / Claude Desktop / Cursor / LM Studio).
pub fn parse_mcp_json(raw: &str) -> Result<Vec<McpServerEntry>> {
    let val: Value = serde_json::from_str(raw)?;
    let servers = val
        .get("mcpServers")
        .and_then(|v| v.as_object())
        .ok_or_else(|| anyhow!("mcp.json must contain a top-level 'mcpServers' object"))?;

    let mut out = Vec::new();
    for (name, cfg) in servers {
        let url = cfg.get("url").and_then(|v| v.as_str()).map(String::from);
        let command = cfg.get("command").and_then(|v| v.as_str()).map(String::from);
        let args = cfg
            .get("args")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let transport = if url.is_some() { "http" } else { "stdio" }.to_string();
        out.push(McpServerEntry {
            id: Uuid::new_v4().to_string(),
            name: name.clone(),
            transport,
            command,
            args,
            url,
            enabled: true,
            allowed_tools: Vec::new(),
            estimated_tokens: 0,
            connected: false,
            tools: Vec::new(),
        });
    }
    Ok(out)
}

/// Probe an MCP server (stdio or Streamable HTTP) via JSON-RPC `initialize` + `tools/list`.
pub async fn probe_mcp_server(server: &McpServerEntry) -> Result<Vec<McpToolInfo>> {
    if server.transport == "http" {
        let url = server
            .url
            .as_deref()
            .ok_or_else(|| anyhow!("HTTP MCP server missing URL"))?;
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()?;

        let _ = client
            .post(url)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {},
                    "clientInfo": { "name": "OpenSkyDive", "version": "0.1.0" }
                }
            }))
            .send()
            .await?;

        let resp = client
            .post(url)
            .json(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }))
            .send()
            .await?
            .json::<Value>()
            .await?;
        Ok(extract_tools(&resp))
    } else {
        let cmd_str = server
            .command
            .clone()
            .ok_or_else(|| anyhow!("Stdio MCP server missing command"))?;
        let args = server.args.clone();
        tokio::task::spawn_blocking(move || probe_stdio(&cmd_str, &args)).await?
    }
}

fn probe_stdio(cmd: &str, args: &[String]) -> Result<Vec<McpToolInfo>> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("no stdin"))?;
    let stdout = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;
    let mut reader = BufReader::new(stdout);

    let init = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "OpenSkyDive", "version": "0.1.0" }
        }
    });
    writeln!(stdin, "{}", init)?;
    let list = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} });
    writeln!(stdin, "{}", list)?;
    stdin.flush()?;

    let mut tools = Vec::new();
    for _ in 0..4 {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            break;
        }
        if let Ok(val) = serde_json::from_str::<Value>(&line) {
            if val.get("id").and_then(|v| v.as_i64()) == Some(2) {
                tools = extract_tools(&val);
                break;
            }
        }
    }
    let _ = child.kill();
    Ok(tools)
}

/// Invoke a tool on an MCP server.
pub async fn call_mcp_tool(server: &McpServerEntry, tool: &str, args: Value) -> Result<Value> {
    if server.transport == "http" {
        let url = server
            .url
            .as_deref()
            .ok_or_else(|| anyhow!("HTTP MCP server missing URL"))?;
        let client = reqwest::Client::new();
        let resp = client
            .post(url)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": tool, "arguments": args }
            }))
            .send()
            .await?
            .json::<Value>()
            .await?;
        Ok(resp)
    } else {
        let cmd_str = server
            .command
            .clone()
            .ok_or_else(|| anyhow!("Stdio MCP server missing command"))?;
        let server_args = server.args.clone();
        let tool_name = tool.to_string();
        tokio::task::spawn_blocking(move || {
            let mut child = Command::new(&cmd_str)
                .args(&server_args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("no stdin"))?;
            let stdout = child.stdout.take().ok_or_else(|| anyhow!("no stdout"))?;
            let mut reader = BufReader::new(stdout);
            writeln!(
                stdin,
                "{}",
                json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"OpenSkyDive","version":"0.1.0"}}})
            )?;
            writeln!(
                stdin,
                "{}",
                json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":tool_name,"arguments":args}})
            )?;
            stdin.flush()?;
            let mut res = json!({});
            for _ in 0..4 {
                let mut line = String::new();
                if reader.read_line(&mut line)? == 0 {
                    break;
                }
                if let Ok(val) = serde_json::from_str::<Value>(&line) {
                    if val.get("id").and_then(|v| v.as_i64()) == Some(2) {
                        res = val;
                        break;
                    }
                }
            }
            let _ = child.kill();
            Ok(res)
        })
        .await?
    }
}

fn extract_tools(val: &Value) -> Vec<McpToolInfo> {
    val.pointer("/result/tools")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    let name = t.get("name")?.as_str()?.to_string();
                    let description = t
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let input_schema = t.get("inputSchema").cloned().unwrap_or(json!({}));
                    let raw_len = serde_json::to_string(t).map(|s| s.len()).unwrap_or(100);
                    Some(McpToolInfo {
                        name,
                        description,
                        input_schema,
                        estimated_tokens: (raw_len / 4).max(20),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// JSON-RPC schema exposed when OpenSkyDive acts as an MCP Server for Antigravity / Cursor / Claude Code.
pub fn server_manifest_tools() -> Value {
    json!([
        {
            "name": "osd_see",
            "description": "Capture current screen digest (focused app, UI Automation elements, dirty ratio).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "osd_act",
            "description": "Execute a natural-language desktop or active-project command through OpenSkyDive.",
            "inputSchema": {
                "type": "object",
                "properties": { "instruction": { "type": "string" } },
                "required": ["instruction"]
            }
        },
        {
            "name": "osd_annotate",
            "description": "Draw a click-through visual annotation (circle/arrow/box/label) over the desktop.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "shape": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "label": { "type": "string" }
                },
                "required": ["x", "y"]
            }
        }
    ])
}
