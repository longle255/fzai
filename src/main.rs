use std::fs::OpenOptions;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use fzai::config::{Config, ConfigOverrides};
use fzai::context::{CollectedContext, ContextOptions, current_path};
use fzai::contract::{PROTOCOL_VERSION, ShellAction};
use fzai::diagnostics;
use fzai::generation::{GenerationRequest, GenerationResult, TargetShell};
use fzai::history::HistoryStore;
use fzai::input::KeyBindings;
use fzai::pipeline::prepare_candidates;
use fzai::provider::{
    CancellationToken, FixtureProvider, OpenAiProvider, Provider, ProviderError, ProviderEvent,
};
use fzai::{app, terminal};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Load configuration from this TOML file.
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Show local diagnostic details. Secrets remain redacted.
    #[arg(long, global = true)]
    debug: bool,
    /// Choose the command-generation provider.
    #[arg(
        long,
        global = true,
        value_enum,
        env = "FZAI_PROVIDER",
        default_value = "openai"
    )]
    provider: ProviderKind,
    /// Generate commands for this shell instead of auto-detecting it.
    #[arg(long, global = true)]
    shell: Option<TargetShellArg>,
    #[arg(long = "shell-widget", global = true, hide = true)]
    _shell_widget: bool,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ProviderKind {
    Openai,
    Fixture,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum TargetShellArg {
    Bash,
    Zsh,
}

impl From<TargetShellArg> for TargetShell {
    fn from(value: TargetShellArg) -> Self {
        match value {
            TargetShellArg::Bash => Self::Bash,
            TargetShellArg::Zsh => Self::Zsh,
        }
    }
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Print the shell integration setup command.
    Init {
        /// Print setup instructions for this shell instead of auto-detecting it.
        #[arg(long, value_enum)]
        shell: Option<TargetShellArg>,
    },
    /// Run a deterministic shell-contract fixture without network access.
    Fixture(FixtureArgs),
    /// Print environment and configuration diagnostics with secrets omitted.
    Doctor,
    /// Print the process contract version and action exit codes.
    Protocol,
    /// Show exactly which local context would be sent to the provider.
    Context,
}

#[derive(Debug, Args)]
struct FixtureArgs {
    /// Return this shell action.
    #[arg(long, value_enum, default_value = "insert")]
    action: FixtureAction,
    /// Return this command to the shell integration.
    #[arg(long, default_value = "printf 'fzai fixture\\n'")]
    command: String,
    /// Render this message on the terminal.
    #[arg(long, default_value = "fzai fixture: rendering through /dev/tty")]
    message: String,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum FixtureAction {
    Insert,
    Execute,
    Cancel,
    Error,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("fzai: {}", diagnostics::redact(&format!("{error:#}")));
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    let cli = Cli::parse();
    let config = Config::load(ConfigOverrides {
        debug: cli.debug.then_some(true),
        config_path: cli.config,
        ..ConfigOverrides::default()
    })?;
    diagnostics::init(config.debug);
    for warning in &config.warnings {
        eprintln!("fzai: warning: {warning}");
    }

    match cli.command {
        Some(Command::Init { shell }) => run_init(shell),
        Some(Command::Fixture(args)) => run_fixture(args),
        Some(Command::Doctor) => Ok(run_doctor(&config)),
        Some(Command::Protocol) => {
            println!("fzai-shell-protocol={PROTOCOL_VERSION}");
            println!("insert=0 execute=10 cancel=130");
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::Context) => run_context_preview(&config),
        None => {
            let shell = cli.shell.map(Into::into).map_or_else(detect_shell, Ok)?;
            run_picker(&config, cli.provider, shell)
        }
    }
}

fn run_init(shell: Option<TargetShellArg>) -> Result<ExitCode> {
    let shell = shell.map(Into::into).map_or_else(detect_shell, Ok)?;
    let shell_name = match shell {
        TargetShell::Bash => "bash",
        TargetShell::Zsh => "zsh",
    };
    let integration = format!("$HOME/.local/share/fzai/fzai.{shell_name}");
    println!("Shell: {shell_name}");
    println!("Add this line to your {shell_name} startup file:");
    println!("source {integration}");
    println!();
    println!("Reload the shell, or run: source {integration}");
    println!("Run `fzai doctor` to verify the integration.");
    Ok(ExitCode::SUCCESS)
}

fn run_context_preview(config: &Config) -> Result<ExitCode> {
    let context = CollectedContext::collect(
        &current_path(),
        ContextOptions {
            include_directory: config.include_directory,
            include_git: config.include_git,
            ..ContextOptions::default()
        },
    )?;
    println!("{}", context.preview()?);
    Ok(ExitCode::SUCCESS)
}

type ProviderResult = Result<GenerationResult, ProviderError>;

enum WorkerEvent {
    Provider(ProviderEvent),
    Finished(ProviderResult),
}

struct ActiveRequest {
    receiver: Receiver<WorkerEvent>,
    cancellation: CancellationToken,
}

fn start_provider_request(
    provider: &Arc<dyn Provider>,
    request: GenerationRequest,
) -> ActiveRequest {
    let cancellation = CancellationToken::default();
    let worker_cancellation = cancellation.clone();
    let provider = Arc::clone(provider);
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let event_sender = sender.clone();
        let result = provider.generate(&request, &worker_cancellation, &move |event| {
            let _ = event_sender.send(WorkerEvent::Provider(event));
        });
        let _ = sender.send(WorkerEvent::Finished(result));
    });
    ActiveRequest {
        receiver,
        cancellation,
    }
}

fn poll_provider_request(
    active: &mut Option<ActiveRequest>,
    app: &mut app::App,
    shell: TargetShell,
) -> Option<app::AppEvent> {
    let mut streamed_delta = String::new();
    let mut response = None;
    let mut disconnected = false;
    if let Some(request) = active.as_ref() {
        loop {
            match request.receiver.try_recv() {
                Ok(WorkerEvent::Provider(ProviderEvent::OutputTextDelta(delta))) => {
                    streamed_delta.push_str(&delta);
                }
                Ok(WorkerEvent::Provider(_)) => {}
                Ok(WorkerEvent::Finished(result)) => {
                    response = Some(result);
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
    }
    if let Some(result) = response {
        if !streamed_delta.is_empty() {
            app.update(app::AppEvent::GenerationDelta(streamed_delta));
        }
        *active = None;
        return Some(match result {
            Ok(result) => app::AppEvent::GenerationFinished(prepare_candidates(result, shell)),
            Err(error) => app::AppEvent::GenerationFailed(error.to_string()),
        });
    }
    if disconnected {
        *active = None;
        return Some(app::AppEvent::GenerationFailed(
            "provider worker stopped before returning a result".into(),
        ));
    }
    (!streamed_delta.is_empty()).then_some(app::AppEvent::GenerationDelta(streamed_delta))
}

fn run_picker(config: &Config, kind: ProviderKind, shell: TargetShell) -> Result<ExitCode> {
    let provider: Arc<dyn Provider> = match kind {
        ProviderKind::Fixture => Arc::new(FixtureProvider),
        ProviderKind::Openai => {
            let provider = OpenAiProvider::new(
                config
                    .api_key
                    .clone()
                    .context("OPENAI_API_KEY is required for the OpenAI provider")?,
                config.model.clone(),
                config.timeout,
            )?;
            let provider = if let Some(base_url) = config.openai_base_url.as_deref() {
                provider.with_base_url(base_url)?
            } else {
                provider
            };
            Arc::new(provider)
        }
    };
    let collected = CollectedContext::collect(
        &current_path(),
        ContextOptions {
            include_directory: config.include_directory,
            include_git: config.include_git,
            ..ContextOptions::default()
        },
    )?;
    let history_store = HistoryStore::new(HistoryStore::default_path());
    let (mut app, history_available) = app_with_history(&history_store);
    app.request_timeout = config.timeout;
    let mut active: Option<ActiveRequest> = None;
    let bindings = KeyBindings::with_overrides(&config.keys)?;
    let action = terminal::run(&mut app, &bindings, |app| {
        if app.phase != app::Phase::Generating {
            if let Some(request) = active.take() {
                request.cancellation.cancel();
            }
            return None;
        }

        if let Some(started) = app.request_started
            && started.elapsed() >= app.request_timeout
        {
            if let Some(request) = active.take() {
                request.cancellation.cancel();
            }
            return Some(app::AppEvent::TimedOut);
        }

        if active.is_none() {
            let request = GenerationRequest {
                prompt: app.prompt.clone(),
                target_shell: shell,
                platform: collected.platform.clone(),
                directory: collected.directory.clone(),
            };
            if let Err(error) = request.validate() {
                return Some(app::AppEvent::GenerationFailed(error.to_string()));
            }
            active = Some(start_provider_request(&provider, request));
        }

        poll_provider_request(&mut active, app, shell)
    });
    if history_available
        && app.history_dirty()
        && let Err(error) = history_store.save(app.history_records())
    {
        eprintln!(
            "fzai: warning: could not save history at {}: {error:#}",
            history_store.path().display()
        );
    }
    let action = action?;
    action.finish().map_err(Into::into)
}

fn app_with_history(store: &HistoryStore) -> (app::App, bool) {
    match store.load() {
        Ok(records) => (app::App::with_history(records), true),
        Err(error) => {
            eprintln!(
                "fzai: warning: could not load history at {}: {error:#}",
                store.path().display()
            );
            (app::App::default(), false)
        }
    }
}

fn detect_shell() -> Result<TargetShell> {
    let shell = std::env::var("FZAI_SHELL")
        .or_else(|_| std::env::var("SHELL"))
        .context("cannot detect shell; pass --shell bash or --shell zsh")?;
    TargetShell::from_str(&shell)
}

fn run_fixture(args: FixtureArgs) -> Result<ExitCode> {
    write_tty(&args.message)?;
    match args.action {
        FixtureAction::Insert => ShellAction::Insert(args.command)
            .finish()
            .map_err(Into::into),
        FixtureAction::Execute => ShellAction::Execute(args.command)
            .finish()
            .map_err(Into::into),
        FixtureAction::Cancel => ShellAction::Cancel.finish().map_err(Into::into),
        FixtureAction::Error => anyhow::bail!("forced fixture error"),
    }
}

fn write_tty(message: &str) -> Result<()> {
    let mut tty = OpenOptions::new()
        .write(true)
        .open("/dev/tty")
        .context("cannot open /dev/tty for rendering")?;
    writeln!(tty, "{message}").context("cannot render fixture to /dev/tty")
}

fn run_doctor(config: &Config) -> ExitCode {
    println!("fzai {}", env!("CARGO_PKG_VERSION"));
    println!("protocol: v{PROTOCOL_VERSION}");
    println!(
        "os/arch: {}/{}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    println!("shell: {}", shell_name());
    println!("stdin tty: {}", io::stdin().is_terminal());
    println!("stdout tty: {}", io::stdout().is_terminal());
    println!("config: {}", config.config_path.display());
    println!("model: {}", config.model);
    println!(
        "provider base URL: {}",
        config
            .openai_base_url
            .as_deref()
            .unwrap_or("https://api.openai.com/v1")
    );
    println!(
        "credential: {}",
        if config.api_key.is_some() {
            "available"
        } else {
            "missing (set OPENAI_API_KEY)"
        }
    );
    println!(
        "terminal: {}",
        std::env::var("TERM").unwrap_or_else(|_| "unknown".into())
    );
    println!("terminal size: {}", terminal_size());
    println!("shell integration: {}", integration_status());
    println!("config permissions: {}", config_permissions(config));
    ExitCode::SUCCESS
}

fn terminal_size() -> String {
    crossterm::terminal::size().map_or_else(
        |error| format!("unavailable ({error})"),
        |(width, height)| format!("{width}x{height}"),
    )
}

fn integration_status() -> &'static str {
    if std::env::var_os("FZAI_SHELL_INTEGRATION").is_some() {
        "loaded"
    } else {
        "not loaded (run `fzai init` for setup instructions)"
    }
}

#[cfg(unix)]
fn config_permissions(config: &Config) -> String {
    use std::os::unix::fs::PermissionsExt;

    match std::fs::metadata(&config.config_path) {
        Ok(metadata) => {
            let mode = metadata.permissions().mode() & 0o777;
            if mode.trailing_zeros() >= 6 {
                format!("secure ({mode:o})")
            } else {
                format!(
                    "too broad ({mode:o}); run chmod 600 {}",
                    config.config_path.display()
                )
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => "not created".into(),
        Err(error) => format!("unavailable ({error})"),
    }
}

#[cfg(not(unix))]
fn config_permissions(_config: &Config) -> String {
    "not checked on this platform".into()
}

fn shell_name() -> String {
    std::env::var("SHELL")
        .ok()
        .and_then(|path| {
            PathBuf::from(path)
                .file_name()
                .map(|name| name.to_string_lossy().into())
        })
        .unwrap_or_else(|| "unknown".into())
}
