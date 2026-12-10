//! MCP servers in Claude Code's entries, as the settings' `mcpServers` and `--mcp-config` give them.
use scramjet::agent::{McpOAuth, McpServer, McpTransport};
use serde_json::Value;
use std::cell::RefCell;
use std::ffi::OsStr;
use std::path::Path;

/// The settings' `mcpServers` (`given`) at `path`, each entry it cannot take named in `warnings`.
pub(super) fn servers(given: &Value, path: &str, warnings: &mut Vec<String>) -> Vec<McpServer> {
    let Value::Object(servers) = given else {
        warnings.push(format!(
            "{path}: mcpServers must be an object of servers by name; ignored"
        ));
        return Vec::new();
    };
    let mut taken = Vec::new();
    for (name, entry) in servers {
        match mcp_server(name, entry) {
            Ok(server) => taken.push(server),
            Err(why) => warnings.push(format!("{path}: mcpServers: {name}: {why}; ignored")),
        }
    }
    taken
}

/// The servers of a `.mcp.json`-shaped object, `{"mcpServers": {NAME: ENTRY, …}}`, as
/// `--mcp-config` gives them; `what` starts each error.
pub(in crate::agent_cli) fn mcp_config(text: &str, what: &str) -> Result<Vec<McpServer>, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| format!("{what}: not JSON: {error}"))?;
    let Some(Value::Object(servers)) = value.get("mcpServers") else {
        return Err(format!(
            r#"{what}: needs "mcpServers", an object of servers by name, as .mcp.json has"#
        ));
    };
    (servers.iter())
        .map(|(name, entry)| {
            mcp_server(name, entry).map_err(|why| format!("{what}: mcpServers: {name}: {why}"))
        })
        .collect()
}

/// `SCRAMJET_MCP_CONFIG`'s servers (`given`): what `--mcp-config` takes, inline JSON or files
/// separated as in `PATH` (relative ones from `cwd`), a later one over an earlier one of its
/// name. One that cannot be read is a warning, so that a modulefile's mistake stops no start.
pub(super) fn environment_servers(
    given: &OsStr,
    cwd: &Path,
    warnings: &mut Vec<String>,
) -> Vec<McpServer> {
    const WHAT: &str = "SCRAMJET_MCP_CONFIG";
    let configs: Vec<(String, String)> = match given.to_str() {
        Some(json) if json.trim_start().starts_with('{') => vec![(json.to_owned(), WHAT.into())],
        _ => (std::env::split_paths(given).filter(|file| !file.as_os_str().is_empty()))
            .filter_map(|file| {
                let what = format!("{WHAT} {}", file.display());
                let path = crate::agent_cli::given_path(&file.to_string_lossy(), cwd);
                match std::fs::read_to_string(&path) {
                    Ok(text) => Some((text, what)),
                    Err(error) => {
                        warnings.push(format!("{what}: {error}; ignored"));
                        None
                    }
                }
            })
            .collect(),
    };
    let mut servers: Vec<McpServer> = Vec::new();
    for (text, what) in configs {
        match mcp_config(&text, &what) {
            Ok(given) => {
                for server in given {
                    servers.retain(|known| known.name != server.name);
                    servers.push(server);
                }
            }
            Err(error) => warnings.push(format!("{error}; ignored")),
        }
    }
    servers
}

/// An entry of `mcpServers`, as Claude Code's: `command`, with `args` and `env`, or for a server
/// over streamable HTTP (`type` `http`), `url` with `headers`. Their `${VAR}` and `${VAR:-default}`
/// are the environment's variables, as Claude Code expands them; an entry naming one unset, with
/// no default, is kept as written and not started.
fn mcp_server(name: &str, entry: &Value) -> Result<McpServer, String> {
    let Value::Object(entry) = entry else {
        return Err("must be an object with a command or a url".to_owned());
    };
    if name.trim().is_empty() {
        return Err("a server needs a name".to_owned());
    }
    let http = match entry.get("type").map(Value::as_str) {
        None => entry.contains_key("url") && !entry.contains_key("command"),
        Some(Some("stdio")) => false,
        Some(Some("http" | "streamable-http")) => true,
        Some(Some("sse")) => {
            return Err(r#"the older HTTP with SSE transport is not supported; give the server's streamable HTTP address with "type": "http""#.to_owned());
        }
        Some(_) => return Err(r#"type must be "stdio" or "http""#.to_owned()),
    };
    let unset = RefCell::new(None);
    let expanded = |text: &str| expanded(text, &unset);
    let strings = |key: &str| match entry.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Object(values)) => (values.iter())
            .map(|(name, value)| match value.as_str() {
                Some(value) => Ok((name.clone(), expanded(value))),
                None => Err(format!("the values of {key} must be strings")),
            })
            .collect(),
        Some(_) => Err(format!("{key} must be an object of strings")),
    };
    if http {
        let url = match entry.get("url") {
            Some(Value::String(url)) if !url.trim().is_empty() => expanded(url.trim()),
            _ => return Err("url must be the server's address".to_owned()),
        };
        let (headers, oauth) = (strings("headers")?, oauth(entry.get("oauth"), &expanded)?);
        if let Some(variable) = unset.take() {
            let entry = McpTransport::Http {
                url,
                headers: Vec::new(),
                oauth: McpOAuth::default(),
            };
            return Ok(unset_server(name, variable, entry));
        }
        return Ok(McpServer::http(name, &url, headers)?.with_oauth(oauth));
    }
    let command = match entry.get("command") {
        Some(Value::String(command)) if !command.trim().is_empty() => expanded(command),
        _ => return Err("command must be the program to run".to_owned()),
    };
    let args = match entry.get("args") {
        None => Vec::new(),
        Some(Value::Array(args)) => (args.iter())
            .map(|arg| {
                arg.as_str()
                    .ok_or("args must be a list of strings".to_owned())
            })
            .map(|arg| arg.map(expanded))
            .collect::<Result<_, _>>()?,
        Some(_) => return Err("args must be a list of strings".to_owned()),
    };
    let env = strings("env")?;
    if let Some(variable) = unset.take() {
        let entry = McpTransport::Program {
            command,
            args,
            env: Vec::new(),
        };
        return Ok(unset_server(name, variable, entry));
    }
    Ok(McpServer {
        name: name.to_owned(),
        transport: McpTransport::Program { command, args, env },
    })
}

fn unset_server(name: &str, variable: String, entry: McpTransport) -> McpServer {
    McpServer {
        name: name.to_owned(),
        transport: McpTransport::Unset {
            variable,
            entry: Box::new(entry),
        },
    }
}

/// An entry's `oauth`, as Claude Code's: `clientId`, `callbackPort`, `authServerMetadataUrl` and
/// `scopes`.
fn oauth(given: Option<&Value>, expanded: &dyn Fn(&str) -> String) -> Result<McpOAuth, String> {
    let Some(given) = given else {
        return Ok(McpOAuth::default());
    };
    let Value::Object(given) = given else {
        return Err("oauth must be an object".to_owned());
    };
    let text = |key: &str| match given.get(key) {
        None => Ok(None),
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(Some(expanded(text.trim()))),
        Some(_) => Err(format!("oauth: {key} must be text")),
    };
    let callback_port = match given.get("callbackPort") {
        None => None,
        Some(port) => match port.as_u64().and_then(|port| u16::try_from(port).ok()) {
            Some(port) if port > 0 => Some(port),
            _ => return Err("oauth: callbackPort must be a port number".to_owned()),
        },
    };
    let metadata = text("authServerMetadataUrl")?;
    if metadata
        .as_deref()
        .is_some_and(|url| !url.starts_with("https://"))
    {
        return Err("oauth: authServerMetadataUrl must use https://".to_owned());
    }
    Ok(McpOAuth {
        client_id: text("clientId")?,
        callback_port,
        metadata,
        scopes: text("scopes")?,
    })
}

/// `text` with each `${VAR}` replaced by the environment's variable `VAR`, and each
/// `${VAR:-default}` by it or, when it is not set, by `default`. A `${VAR}` not set is left as it
/// is, the first such named in `unset`.
fn expanded(text: &str, unset: &RefCell<Option<String>>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("${") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let inner = after.find('}').map(|end| &after[..end]);
        let (name, default) = match inner.map(|inner| inner.split_once(":-")) {
            Some(Some((name, default))) => (name, Some(default)),
            _ => (inner.unwrap_or(""), None),
        };
        let named = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let Some(inner) = inner.filter(|_| named) else {
            out.push_str("${");
            rest = after;
            continue;
        };
        match (std::env::var(name), default) {
            (Ok(value), _) => out.push_str(&value),
            (Err(_), Some(default)) => out.push_str(default),
            (Err(_), None) => {
                unset.borrow_mut().get_or_insert_with(|| name.to_owned());
                out.push_str(&rest[at..at + 3 + inner.len()]);
            }
        }
        rest = &after[inner.len() + 1..];
    }
    out.push_str(rest);
    out
}
