mod server;

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use svault_core::export::{export_chirp_csv, export_manila_envelope, export_zero_js_static};
use svault_engine::llm::LlmConfig;
use svault_engine::mcp::serve_stdio_mcp;
use svault_engine::SvaultEngine;
use svault_net::NetworkCeiling;
use svault_ui::theme::{discover_all_themes, resolve_theme};
use svault_ui::tui::run_tui;

#[derive(Parser)]
#[command(
    name = "svault",
    version,
    about = "SVault — Air-gap-first offline knowledge vault, ternary triple graph, CIA Factbook/Globe/Maps workstation & MCP server"
)]
struct Cli {
    /// Relocatable vault data directory
    #[arg(long, env = "SVAULT_DATA_DIR", default_value = ".svault-data")]
    data_dir: PathBuf,

    /// Startup network ceiling: permit toggling Online mode for pack/feed/OSINT fetches
    #[arg(long, env = "SVAULT_ALLOW_NETWORK", default_value_t = false)]
    allow_network: bool,

    /// Pin an additional local/LAN OpenAI-compatible LLM origin (repeatable, e.g. http://<lan-host>:8080)
    #[arg(long = "llm-origin", env = "SVAULT_LLM_ORIGIN")]
    llm_origins: Vec<String>,

    /// Default LLM mode: none | local | lan
    #[arg(long, env = "SVAULT_LLM_MODE", default_value = "none")]
    llm_mode: String,

    /// Default LLM base URL (must match a pinned origin)
    #[arg(long, env = "SVAULT_LLM_URL", default_value = "http://127.0.0.1:11434")]
    llm_url: String,

    /// Default LLM model ID (auto-discovered via /v1/models if blank)
    #[arg(long, env = "SVAULT_LLM_MODEL", default_value = "")]
    llm_model: String,

    /// Optional socks5h:// proxy for online fetches
    #[arg(long, env = "SVAULT_SOCKS5H_PROXY")]
    socks5h_proxy: Option<String>,

    /// Initial theme slug (titanium | charcoal | holodeck-tactical | e-ink | omarchy)
    #[arg(long, env = "SVAULT_THEME", default_value = "titanium")]
    theme: String,

    /// Use SQLite DELETE journal mode instead of WAL (safe on USB/FAT32/SD)
    #[arg(long, default_value_t = true)]
    portable_journal: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the captured Rust Web UI & API/MCP server
    Serve {
        #[arg(long, default_value = "127.0.0.1:7480")]
        bind: SocketAddr,
        #[arg(long, env = "SVAULT_REMOTE_TOKEN")]
        remote_token: Option<String>,
    },
    /// Launch the 100% keyboard-driven Ratatui TUI
    Tui,
    /// Hybrid offline search (FTS5 + Ternary Triples + Property Graph)
    Search { query: String },
    /// Query the format-agnostic Ternary Triple Index (SPO / POS / OSP)
    Triple {
        #[arg(short, long)]
        subject: Option<String>,
        #[arg(short, long)]
        predicate: Option<String>,
        #[arg(short, long)]
        object: Option<String>,
    },
    /// Look up a World Factbook country dossier
    Factbook { country: String },
    /// Ask SVault (verbatim-only on critical life-safety queries; grounded LLM otherwise)
    Ask { question: String },
    /// Manage knowledge packs (list, import local Parquet/JSONL/CSV/MD/ZIM/pack.toml, enable/disable)
    Pack {
        #[command(subcommand)]
        action: PackCmd,
    },
    /// Generate zero-compute disaster exports (zero_js_static | manila_envelope | chirp_csv)
    Export {
        kind: String,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Run the JSON-RPC 2.0 MCP server over stdio
    Mcp,
    /// Inspect or WCAG-check built-in & Omarchy themes
    Theme {
        #[arg(long)]
        check: Option<String>,
    },
    /// Print vault health, stats, network ceiling, and theme status
    Doctor,
}

#[derive(Subcommand)]
enum PackCmd {
    List,
    Import {
        path: PathBuf,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        category: Option<String>,
    },
    Enable { id: String },
    Disable { id: String },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();

    let mut ceiling = NetworkCeiling::default();
    ceiling.allow_internet = cli.allow_network;
    ceiling.socks5h_proxy = cli.socks5h_proxy.clone();
    // Pin any explicit --llm-origin / SVAULT_LLM_ORIGIN hosts alongside loopback defaults.
    for o in &cli.llm_origins {
        if !ceiling.pinned_llm_origins.contains(o) {
            ceiling.pinned_llm_origins.push(o.clone());
        }
    }

    let initial_llm = LlmConfig {
        mode: cli.llm_mode.clone(),
        base_url: cli.llm_url.clone(),
        model: cli.llm_model.clone(),
        api_key: None,
        api_key_configured: false,
        available_models: Vec::new(),
    };

    let engine = SvaultEngine::open(
        cli.data_dir.clone(),
        ceiling,
        initial_llm,
        cli.portable_journal,
    )?;

    match cli.command {
        Commands::Serve { bind, remote_token } => {
            server::run_server(engine, bind, &cli.theme, remote_token).await?;
        }
        Commands::Tui => {
            run_tui(engine, &cli.theme).await?;
        }
        Commands::Search { query } => {
            let res = engine.hybrid_search(&query, 10)?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Commands::Triple {
            subject,
            predicate,
            object,
        } => {
            let rows = engine.store().query_triples(
                subject.as_deref(),
                predicate.as_deref(),
                object.as_deref(),
                100,
            )?;
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        Commands::Factbook { country } => {
            match engine.store().get_factbook(&country)? {
                Some(d) => println!("{}", serde_json::to_string_pretty(&d)?),
                None => eprintln!("Country '{country}' not found in enabled packs."),
            }
        }
        Commands::Ask { question } => {
            let res = engine.ask(&question, &[]).await?;
            println!("{}", serde_json::to_string_pretty(&res)?);
        }
        Commands::Pack { action } => match action {
            PackCmd::List => {
                println!("{}", serde_json::to_string_pretty(&engine.store().list_packs()?)?);
            }
            PackCmd::Import {
                path,
                id,
                name,
                category,
            } => {
                let rep = engine.import_local_pack(
                    &path,
                    id.as_deref(),
                    name.as_deref(),
                    category.as_deref(),
                )?;
                println!("{}", serde_json::to_string_pretty(&rep)?);
            }
            PackCmd::Enable { id } => {
                engine.toggle_pack(&id, true)?;
                println!("Enabled pack: {id}");
            }
            PackCmd::Disable { id } => {
                engine.toggle_pack(&id, false)?;
                println!("Disabled pack: {id}");
            }
        },
        Commands::Export { kind, out } => {
            let out_dir = out.unwrap_or_else(|| engine.data_dir().join("exports").join(&kind));
            let sum = match kind.as_str() {
                "zero_js_static" => export_zero_js_static(engine.store(), &out_dir)?,
                "manila_envelope" => export_manila_envelope(engine.store(), &out_dir)?,
                "chirp_csv" => export_chirp_csv(&out_dir.join("svault-radio-rxonly.csv"))?,
                other => anyhow::bail!("unknown export kind '{other}' (use zero_js_static | manila_envelope | chirp_csv)"),
            };
            println!("{}", serde_json::to_string_pretty(&sum)?);
        }
        Commands::Mcp => {
            serve_stdio_mcp(engine).await?;
        }
        Commands::Theme { check } => {
            if let Some(slug) = check {
                let t = resolve_theme(&slug);
                println!("Theme: {} ({}) [{}]", t.name, t.slug, t.source);
                for (pair, ratio, pass) in t.contrast_report() {
                    println!("  {:<22} {:5.2}:1  {}", pair, ratio, if pass { "PASS" } else { "FAIL" });
                }
            } else {
                for t in discover_all_themes() {
                    println!("{:<22} {:<26} [{}]", t.slug, t.name, t.source);
                }
            }
        }
        Commands::Doctor => {
            let snap = engine.status_snapshot()?;
            println!("{}", serde_json::to_string_pretty(&snap)?);
        }
    }

    Ok(())
}
