//! `scramjet mcp login NAME` and `scramjet mcp logout NAME`: an MCP server's sign-in from a
//! shell, as `claude mcp` and `codex mcp login` name them. The page opens in the browser unless
//! `--no-browser`; the browser comes back by itself, or the address it ended on is pasted at the
//! `URL >` prompt, as when it runs on another machine than Scramjet.
use super::{clipboard, console, login::open_in_browser, settings::Settings};
use scramjet::agent::{McpServer, McpSignIn, login, mcp_logout};
use std::io::{BufRead, Write};
use std::sync::{atomic::AtomicBool, mpsc};

pub(super) const USAGE: &str =
    "Usage: scramjet mcp login NAME [--no-browser] [--client-secret] | logout NAME";

/// Runs `mcp` with its `arguments`; `None` for another command.
pub(super) fn run(command: &str, arguments: &[String]) -> Option<Result<(), String>> {
    if command != "mcp" {
        return None;
    }
    Some(match arguments {
        [help] if help == "--help" || help == "-h" => {
            outln!("{USAGE}");
            Ok(())
        }
        [action, name, flags @ ..] if action == "login" => sign_in(name, flags),
        [action, name] if action == "logout" => sign_out(name),
        _ => Err(USAGE.to_owned()),
    })
}

/// The server the settings or `SCRAMJET_MCP_CONFIG` name `name`.
fn server(name: &str) -> Result<McpServer, String> {
    let settings = Settings::load();
    for warning in &settings.warnings {
        eprintln!("Warning: {warning}");
    }
    let servers = &settings.mcp_servers;
    if let Some(server) = servers.iter().find(|server| server.name == name) {
        return Ok(server.clone());
    }
    let names: Vec<&str> = servers.iter().map(|server| server.name.as_str()).collect();
    let (listing, key) = match std::env::var_os("SCRAMJET_MCP_CONFIG") {
        Some(_) => (
            "the settings and SCRAMJET_MCP_CONFIG list",
            "mcpServers, SCRAMJET_MCP_CONFIG",
        ),
        None => ("the settings list", "mcpServers"),
    };
    Err(match names.is_empty() {
        true => format!("no MCP server is named {name}: {listing} none ({key})"),
        false => format!(
            "no MCP server is named {name}; {listing} {}",
            names.join(", ")
        ),
    })
}

fn sign_in(name: &str, flags: &[String]) -> Result<(), String> {
    let (mut browser, mut ask_secret) = (true, false);
    for flag in flags {
        match flag.as_str() {
            "--no-browser" => browser = false,
            "--client-secret" => ask_secret = true,
            _ => return Err(USAGE.to_owned()),
        }
    }
    let server = server(name)?;
    let auth = login::auth_file().ok_or("neither XDG_CONFIG_HOME nor HOME is set")?;
    let given = std::env::var("MCP_CLIENT_SECRET")
        .ok()
        .filter(|s| !s.is_empty());
    let secret = match (given, ask_secret) {
        (Some(secret), _) => Some(secret),
        (None, true) => Some(typed_secret()?),
        (None, false) => None,
    };
    let cancel = AtomicBool::new(false);
    let signing = McpSignIn::start(&server, secret, &cancel)?;
    // A remote session's browser is on the user's own machine.
    browser &= !clipboard::remote();
    if browser {
        open_in_browser(&signing.url);
    }
    let opened = if browser { " that opened" } else { "" };
    outln!(
        "Sign in to {name} in the browser{opened}, or open this page in the one you choose:\n\n{}\n",
        signing.url
    );
    outln!(
        "{}",
        match signing.listening() {
            true => "If the browser runs on another machine, paste here the address it ended on.",
            false => "Its callback port is taken: paste here the address the browser ended on.",
        }
    );
    let (paste, pasted) = mpsc::channel();
    // Read until a line holds something: the sign-in ends with the browser's answer otherwise.
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        loop {
            out!("URL > ");
            let _ = std::io::stdout().flush();
            let mut line = String::new();
            match stdin.lock().read_line(&mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) if line.trim().is_empty() => {}
                Ok(_) => {
                    let _ = paste.send(line);
                    return;
                }
            }
        }
    });
    let answered = AtomicBool::new(false);
    signing.finish(&pasted, &answered, &auth, &cancel)?;
    outln!(
        "\n✓ Signed in to {name}. Credentials saved to {}\nA session running uses it from /mcp \
         reconnect {name}.",
        auth.display()
    );
    Ok(())
}

/// The client's secret, typed without echo when the input is a terminal.
fn typed_secret() -> Result<String, String> {
    let mode = console::Mode::get();
    out!("Client secret: ");
    let _ = std::io::stdout().flush();
    if let Some(mode) = &mode {
        let _ = mode.hidden().set();
    }
    let mut line = String::new();
    let read = std::io::stdin().lock().read_line(&mut line);
    if let Some(mode) = &mode {
        let _ = mode.set();
        outln!();
    }
    read.map_err(|error| error.to_string())?;
    let secret = line.trim().to_owned();
    match secret.is_empty() {
        true => Err("no client secret was given".to_owned()),
        false => Ok(secret),
    }
}

fn sign_out(name: &str) -> Result<(), String> {
    let auth = login::auth_file().ok_or("neither XDG_CONFIG_HOME nor HOME is set")?;
    match mcp_logout(&auth, name)? {
        true => outln!(
            "Signed out of {name}: its tokens were removed from {}",
            auth.display()
        ),
        false => outln!("{name} was not signed in"),
    }
    Ok(())
}
