//! The command line of the Private AI Framework (`pai`).

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand};

use crate::server_control::{self, ConfigFile};
use crate::{bench, model_profiles, server_cfg, strata_import, strings};

// ── Command definitions (clap) ───────────────────────────────────────────

#[derive(Parser, Debug)]
#[command(
    name = "pai",
    version,
    about = "Configure the Private AI Framework: llama-server and model profiles."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
    /// The instance the command acts on: an id, or the name it shows.
    #[arg(long, global = true)]
    pub instance: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Server-wide settings (server.ini).
    #[command(subcommand)]
    Server(ServerCmd),
    /// Open the framework's web UI in the browser, at the address its service
    /// listens at.
    Web,
    /// Per-model profiles (models.ini).
    #[command(name = "model-profile", subcommand)]
    ModelProfile(ModelProfileCmd),
    /// The instance profiles of the manager's pool (instance-profiles.ini).
    #[command(name = "instance-profile", subcommand)]
    InstanceProfile(InstanceProfileCmd),
    /// The instances of the manager's record (instances.ini).
    #[command(name = "instance", subcommand)]
    Instance(InstanceCmd),
    /// Control the llama-server process.
    #[command(subcommand)]
    Control(ControlCmd),
    /// Benchmarks that run unattended (the GUI's Benchmark tab, in a loop).
    #[command(subcommand)]
    Bench(BenchCmd),
    /// The configuration files as a whole.
    #[command(subcommand)]
    Config(ConfigCmd),
    /// The gateway's API keys: create, list and delete them.
    #[command(subcommand)]
    Key(KeyCmd),
    /// The gateway's own switch: `on` starts it now and at every boot, `off`
    /// stops it and keeps it stopped.
    Gateway {
        /// `on` or `off`.
        on_off: Option<String>,
    },
    /// Strata's own configuration, brought into the manager's profiles (Linux).
    #[command(subcommand)]
    Strata(StrataCmd),
    /// The framework's own settings of this node: shown and written.
    #[command(subcommand)]
    Node(NodeCmd),
}

/// The gateway's API keys (GW2c): the manager keeps them.
#[derive(Subcommand, Debug)]
pub enum KeyCmd {
    /// Make a key named `name`: its text goes to stdout once, the note about it to stderr.
    Create { name: String },
    /// List the keys: id, name, creation time (UTC) and creator. Never a text.
    List,
    /// Delete the key of `id`.
    Delete { id: String },
}

/// Strata's own commands: its hand-made conf brought into the manager's profiles.
#[derive(Subcommand, Debug)]
pub enum StrataCmd {
    /// Import a strata.conf and the run config its PROFILE names: makes a server profile, a model
    /// profile, an instance profile with its Shadow, and an instance that is not started.
    Import {
        /// The conf to import, such as /opt/strata-hip/bin/strata.conf.
        conf: String,
    },
}

/// The framework's own settings (NS4b): the manager reads and writes them, the
/// command line shows and writes them.
#[derive(Subcommand, Debug)]
pub enum NodeCmd {
    /// Show the settings as the node uses them, and the gateway's state.
    Show,
    /// Write one setting; an empty value removes the file's line, the default
    /// then applying.
    Set(NodeSet),
    /// The machine's interfaces with their addresses, as the manager lists
    /// them (BL5): the names a bind choice may hold.
    Interfaces,
}

/// `pai node set`'s args: the setting to write, with the value its own shape
/// takes (NS4b, GQ4).
#[derive(Args, Debug)]
pub struct NodeSet {
    /// The setting to write.
    #[command(subcommand)]
    pub setting: NodeSetting,
}

/// A setting `pai node set` writes (NS4b, GQ4): the closed list, the command
/// line's spelling of the manager's names (`web.listen`, `gateway.listen`,
/// `gateway`, `node.engine-ports`, `node.models-dir`, `web.session-idle`). Each variant is the
/// setting's own value shape: a listen setting takes the literal `ip:port`
/// line or the bind choice with its port (BL5, ARCHITECTURE.md "Bind
/// addresses as a choice, and a dynamic port"), the two one choice; `gateway`
/// takes its address and its four figures (GQ4); the two plain settings take
/// a line.
#[derive(Subcommand, Debug)]
pub enum NodeSetting {
    /// The web UI's address (`bff.ini`, `[Bff] Bind` and `Port`; an earlier
    /// `Listen` when there is no `Bind`).
    WebListen(ListenValue),
    /// The gateway's address (`gateway.ini`, `[Gateway] Bind` and `Port`; an
    /// earlier `Listen` when there is no `Bind`).
    GatewayListen(ListenValue),
    // GQ4, ARCHITECTURE.md "Waiting for a place": the slice id and the design
    // file stay out of the help (GQ4b 2).
    /// The gateway's address and its four figures in one save: the flags given
    /// are the value, the file's lines the flags left out.
    Gateway(GatewayValue),
    /// The instances' port range (`manager.ini`, `[Node] EnginePorts`).
    EnginePorts {
        /// The value to write: the range; empty removes the line.
        value: String,
    },
    /// The node's models folder (`manager.ini`, `[Node] ModelsDir`; NS6).
    ModelsDir {
        /// The value to write: the folder; empty removes the line.
        value: String,
    },
    /// The web UI session's idle limit in minutes (`bff.ini`, `[Bff]
    /// SessionIdle`).
    SessionIdle {
        /// The value to write: the minutes; `default` or empty removes the line.
        value: String,
    },
}

/// The address a listen setting takes: the literal `ip:port` line, or the
/// bind choice with its port (BL5), the two one choice; an empty value
/// removes the line.
#[derive(Args, Debug)]
#[command(group(
    clap::ArgGroup::new("form").required(true).args(["value", "bind"])
))]
pub struct ListenValue {
    /// The value to write: an `ip:port` literal; empty removes the line.
    pub value: Option<String>,
    /// The bind choice: `all`, `localhost`, or interface names separated by
    /// commas. With `--port`, it writes the setting as the choice.
    #[arg(long, conflicts_with = "value", requires = "port")]
    pub bind: Option<String>,
    /// The port the bind choice listens on: 1 to 65535, the fixed listen port
    /// (only an instance's port is drawn).
    #[arg(
        long,
        requires = "bind",
        value_parser = clap::value_parser!(u16).range(1..=65535)
    )]
    pub port: Option<u16>,
}

/// `pai node set gateway`'s value (GQ4, GW5c, GQ7b): the gateway's address,
/// its five figures, the keepalive switch, its three figures and the switching
/// figures. Each flag is
/// one member of the value the write sends; the flags
/// left out are left out of the value, so the file's lines stay.
#[derive(Args, Debug, Default)]
#[command(group(
    clap::ArgGroup::new("form")
        .required(true)
        .multiple(true)
        .args([
            "bind",
            "port",
            "in_flight",
            "queue_length",
            "queue_wait",
            "body_size",
            "affinity_ttl",
            "keepalive",
            "keepalive_idle",
            "keepalive_interval",
            "keepalive_count",
        ])
))]
pub struct GatewayValue {
    /// The bind choice: `all`, `localhost`, or interface names separated by
    /// commas. With `--port`, the gateway listens on the choice at the port.
    #[arg(long, requires = "port")]
    pub bind: Option<String>,
    /// The port the bind choice listens on: 1 to 65535, the fixed listen port
    /// (only an instance's port is drawn).
    #[arg(
        long,
        requires = "bind",
        value_parser = clap::value_parser!(u16).range(1..=65535)
    )]
    pub port: Option<u16>,
    /// Requests the gateway runs at once: a whole number, or `default`.
    #[arg(long, value_parser = figure_flag)]
    pub in_flight: Option<FigureFlag>,
    /// Requests waiting for a place: a whole number, or `default`.
    #[arg(long, value_parser = figure_flag)]
    pub queue_length: Option<FigureFlag>,
    /// Seconds a request waits for a place: a whole number, or `default`.
    #[arg(long, value_parser = figure_flag)]
    pub queue_wait: Option<FigureFlag>,
    /// The request body's size in MiB: a whole number, or `default`.
    #[arg(long, value_parser = figure_flag)]
    pub body_size: Option<FigureFlag>,
    /// Seconds a conversation stays on the backend it chose: a whole number,
    /// or `default`.
    #[arg(long, value_parser = figure_flag)]
    pub affinity_ttl: Option<FigureFlag>,
    /// The gateway's TCP keepalive on its sockets: `on`, `off`, or `default`.
    #[arg(long, value_parser = switch_flag)]
    pub keepalive: Option<SwitchFlag>,
    /// Seconds before the first keepalive probe: a whole number, or `default`.
    #[arg(long, value_parser = figure_flag)]
    pub keepalive_idle: Option<FigureFlag>,
    /// Seconds between the keepalive probes: a whole number, or `default`.
    #[arg(long, value_parser = figure_flag)]
    pub keepalive_interval: Option<FigureFlag>,
    /// Keepalive probes before a silent peer is dropped: a whole number, or
    /// `default`.
    #[arg(long, value_parser = figure_flag)]
    pub keepalive_count: Option<FigureFlag>,
    #[command(flatten)]
    pub switch: SwitchFlags,
}

/// The nine switching figures' flags, in the order of
/// [`SWITCH_KEYS`](pai_core::gateway_cfg::SWITCH_KEYS): each its long name,
/// its help and the key of its `node show` line.
const SWITCH_FLAGS: [(&str, &str, &str); 9] = [
    (
        "switch-stay",
        "Seconds a started engine runs before a switch may stop it",
        "node-show-gateway-switch-stay",
    ),
    (
        "switch-idle",
        "Seconds an engine must have had no work before a switch",
        "node-show-gateway-switch-idle",
    ),
    (
        "switch-cooling",
        "Seconds before a target that failed is tried again",
        "node-show-gateway-switch-cooling",
    ),
    (
        "switch-close",
        "Seconds of the close that confirms an engine is idle",
        "node-show-gateway-switch-close",
    ),
    (
        "switch-stop",
        "Seconds to wait for the engines to stop",
        "node-show-gateway-switch-stop",
    ),
    (
        "switch-start",
        "Seconds to wait for the target to be ready",
        "node-show-gateway-switch-start",
    ),
    (
        "switch-wait",
        "Seconds a request is held at most",
        "node-show-gateway-switch-wait",
    ),
    (
        "switch-held",
        "Requests that may be held without a place",
        "node-show-gateway-switch-held",
    ),
    (
        "switch-retry-after",
        "Seconds of the Retry-After of a switching refusal",
        "node-show-gateway-switch-retry-after",
    ),
];

/// The switching figures given, in the order of [`SWITCH_FLAGS`]; built from
/// that table, so no flag is written out.
#[derive(Debug, Default)]
pub struct SwitchFlags([Option<FigureFlag>; 9]);

impl clap::Args for SwitchFlags {
    fn augment_args(cmd: clap::Command) -> clap::Command {
        SWITCH_FLAGS.iter().fold(cmd, |cmd, &(name, help, _)| {
            cmd.arg(
                clap::Arg::new(name)
                    .long(name)
                    .value_name("N")
                    .help(format!("{help}: a whole number, or `default`"))
                    .value_parser(figure_flag)
                    .group("form"),
            )
        })
    }

    fn augment_args_for_update(cmd: clap::Command) -> clap::Command {
        Self::augment_args(cmd)
    }
}

impl clap::FromArgMatches for SwitchFlags {
    fn from_arg_matches(matches: &clap::ArgMatches) -> Result<Self, clap::Error> {
        Ok(Self(
            SWITCH_FLAGS.map(|(name, ..)| matches.get_one(name).copied()),
        ))
    }

    fn update_from_arg_matches(&mut self, matches: &clap::ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

/// One of the gateway's figures as `pai node set gateway` takes it (GQ4): a
/// whole number, or [`FIGURE_DEFAULT`], which sends `null`, the file's line
/// removed and the default then applying.
#[derive(Clone, Copy, Debug)]
pub enum FigureFlag {
    /// A whole number; the manager judges it against the figure's bounds.
    Number(u32),
    /// `default`: the file's line removed.
    Default,
}

/// The figure flag's word for the file's line removed.
const FIGURE_DEFAULT: &str = "default";

/// A figure flag's text: a whole number, or `default`.
fn figure_flag(text: &str) -> Result<FigureFlag, String> {
    if text == FIGURE_DEFAULT {
        return Ok(FigureFlag::Default);
    }
    text.parse::<u32>().map(FigureFlag::Number).map_err(|_| {
        let value = text.to_string();
        let alternative = FIGURE_DEFAULT.to_string();
        strings::fill("not-whole-number-or", &[&value, &alternative])
    })
}

/// The keepalive switch as `pai node set gateway` takes it (GQ7b): `on`,
/// `off`, or [`FIGURE_DEFAULT`], which sends `null`, the file's line removed
/// and the default then applying.
#[derive(Clone, Copy, Debug)]
pub enum SwitchFlag {
    /// `on`: the switch's line `true`.
    On,
    /// `off`: the switch's line `false`.
    Off,
    /// `default`: the file's line removed.
    Default,
}

/// A switch flag's text: `on`, `off`, or `default`.
fn switch_flag(text: &str) -> Result<SwitchFlag, String> {
    match text {
        "on" => Ok(SwitchFlag::On),
        "off" => Ok(SwitchFlag::Off),
        FIGURE_DEFAULT => Ok(SwitchFlag::Default),
        other => {
            let value = other.to_string();
            Err(strings::fill("not-on-off-or-default", &[&value]))
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum BenchCmd {
    /// Benchmark one model profile as it is, or once per value of ONE of its keys.
    ///
    /// Measured by the same engine the Benchmark tab uses, each finished leg a
    /// run of one bench.db campaign. Without --key the model profile is measured as
    /// models.ini has it, and the file is not touched. With --key and
    /// --values each value is written to the file that holds the key (models.ini,
    /// or the instance profile's entry `[<profile>/<model>]` for a placement key,
    /// IP7b) and the key is put back afterwards; a live sweep restarts
    /// llama-server per value, because the key rides the child's launch args.
    // Boxed for the reason `ServerSet` is: one payload-carrying variant next to
    // the small ones would otherwise blow clippy's size threshold as the flags
    // grow. clap unwraps the Box itself, so the CLI surface is unchanged.
    Run(Box<BenchRun>),
    /// Read bench.db: campaigns, models, machines, prompts, runs, summary,
    /// results, one run, the parameters two runs differ in, or any SELECT.
    Query(Box<BenchQuery>),
    /// Record a campaign's answer, the conclusion its runs support.
    Answer {
        /// The campaign's name (as `bench query campaigns` lists it).
        campaign: String,
        /// The answer, as it should read in the database.
        text: String,
        /// The database; default the working one under the data directory.
        #[arg(long)]
        db: Option<std::path::PathBuf>,
    },
    /// Copy campaigns, with everything their runs point at, into another
    /// bench.db (the repo's benchmarks/bench.db). The run logs stay behind.
    Publish {
        /// Campaign names.
        #[arg(required = true)]
        campaigns: Vec<String>,
        /// The database to copy into.
        #[arg(long)]
        to: std::path::PathBuf,
        /// The database to copy from; default the working one.
        #[arg(long)]
        from: Option<std::path::PathBuf>,
    },
}

#[derive(Args, Debug)]
pub struct BenchQuery {
    #[command(subcommand)]
    pub what: QueryWhat,
    /// The database; default the working one under the data directory (the
    /// repo's is benchmarks/bench.db).
    #[arg(long, global = true)]
    pub db: Option<std::path::PathBuf>,
    /// table, csv or json.
    #[arg(long, global = true, default_value = "table", value_parser = ["table", "csv", "json"])]
    pub format: String,
    /// Keep long text cells whole.
    #[arg(long, global = true)]
    pub full: bool,
    /// Parameter columns to add to runs and summary, comma-separated
    /// (ctx-size,cache-type-k).
    #[arg(long, global = true, value_delimiter = ',')]
    pub show: Vec<String>,
    /// Campaign name contains TEXT.
    #[arg(long, global = true)]
    pub campaign: Option<String>,
    /// Model name, file or quant contains TEXT.
    #[arg(long, global = true)]
    pub model: Option<String>,
    /// The run computed on a GPU named like TEXT (r9700, 4070).
    #[arg(long, global = true)]
    pub gpu: Option<String>,
    /// The model profile's device contains TEXT (ROCm0, Vulkan).
    #[arg(long, global = true)]
    pub device: Option<String>,
    /// llama.cpp tag (v0.7.0).
    #[arg(long, global = true)]
    pub llama: Option<String>,
    /// ok, load-oom, run-oom, crash, error, interrupted.
    #[arg(long, global = true)]
    pub status: Option<String>,
    /// Runs started on or after DATE (2026-10-16).
    #[arg(long, global = true)]
    pub since: Option<String>,
    /// K=V (equals) or K~V (contains), any scope; repeatable.
    #[arg(long, global = true)]
    pub param: Vec<String>,
    /// results only: one prompt or llama-bench test.
    #[arg(long, global = true)]
    pub prompt: Option<String>,
}

#[derive(Subcommand, Debug)]
pub enum QueryWhat {
    /// The campaigns: question, answer, runs.
    Campaigns,
    /// The models tested, with runs and campaigns.
    Models,
    /// The machines: CPU, RAM, GPUs, OS.
    Machines,
    /// The prompts, with their token counts.
    Prompts,
    /// One line per run.
    Runs,
    /// One line per run and prompt (or test): mean +- sd of prefill and decode.
    Summary,
    /// One line per request (or llama-bench repetition).
    Results,
    /// Everything about one run.
    Run { id: i64 },
    /// The parameters that differ between two runs.
    Diff { a: i64, b: i64 },
    /// Any read-only query.
    Sql { query: String },
}

#[derive(Args, Debug)]
pub struct BenchRun {
    /// Model profile id to benchmark (as in `model-profile list`).
    #[arg(long)]
    pub model_profile: String,
    /// The models.ini key to vary, e.g. spec-draft-n-max. Omitted (with
    /// --values) = the model profile as it is, one leg.
    #[arg(long, requires = "values")]
    pub key: Option<String>,
    /// Values to measure: `2,3,4`, the inclusive range `2..8`, or, when a value
    /// itself contains a comma (device, tensor-split), `;`-separated:
    /// `Vulkan1,CUDA0;CUDA0`. `unset` removes the key for that leg.
    #[arg(long, requires = "key")]
    pub values: Option<String>,
    /// live = the running llama-server (real prompt, the model profile's drafter);
    /// synthetic = llama-bench (no prompt, no sampler, llama-server must be down).
    #[arg(long, default_value = "live", value_parser = ["live", "synthetic"])]
    pub mode: String,
    /// Repetitions per value.
    #[arg(long)]
    pub reps: Option<i32>,
    /// What the model profile is left on when the sweep ends.
    #[arg(long, default_value = "original", value_parser = ["original", "best", "last"])]
    pub apply: String,
    /// Treat this as the value the key had before the sweep, instead of reading
    /// it from models.ini. For after an interrupted sweep, which leaves the key
    /// on one of its leg values (the value to pass is in its pending marker,
    /// and the sweep warns naming both).
    #[arg(long, requires = "key")]
    pub restore_to: Option<String>,
    /// Live only: the prompt to send, inline. The one source that is not a
    /// file, and the report says so rather than naming one.
    #[arg(long, conflicts_with = "prompt_file")]
    pub prompt: Option<String>,
    /// Live only: read the prompt from a UTF-8 file. The way to measure the
    /// regime a long conversation actually runs in: a decode rate at 40k of
    /// context is a different number from the same setting's rate at 2k, and a
    /// prompt that size does not fit on a command line.
    ///
    /// With neither flag, the file the Benchmark tab uses (settings.ini
    /// `BenchPromptFile`, default the shipped `bench-prompt-43k-1.0.txt` in
    /// share/benchmarks/prompts), so a scripted sweep and a run from the GUI
    /// measure the same text. A `.json` prompt is a conversation with tools
    /// (`{"messages": [...], "tools": [...]}`), sent as given; an `image_file`
    /// part in it is an image, fitted into `--image-size` when sent.
    #[arg(long)]
    pub prompt_file: Option<std::path::PathBuf>,
    /// Live only: sampling temperature, or `preset` to leave the model profile's alone.
    /// Defaults to 0, which is what makes two legs comparable.
    #[arg(long)]
    pub temp: Option<String>,
    /// Live only: output cap per repetition. Omitted (or 0) = no cap: the
    /// request carries no `max_tokens` and the model stops on its own (or at
    /// the model profile's `n-predict`), so the output length is part of the result.
    #[arg(long)]
    pub max_tokens: Option<i32>,
    /// Live only: the box an image prompt's image is fitted into when sent,
    /// `WxH` (aspect kept, never enlarged) or `original`. Default 1344x896,
    /// `standard`'s `ImageSize`. A prompt without an image ignores it.
    #[arg(long)]
    pub image_size: Option<String>,
    /// Live only: an image file sent in place of every image prompt's own
    /// (JPEG or PNG), fitted into `--image-size`. Recorded as `image` and
    /// `image-sha256`; beside `--spec` the runs are derived from it.
    #[arg(long)]
    pub image: Option<std::path::PathBuf>,
    /// Live only: requests per repetition. `single` (default) sends one;
    /// the others send one per slot of the model profile at once (N = `parallel`,
    /// absent = 4; N >= 2), each pinned with `id_slot`: `prefill` (all N
    /// prefill the whole prompt), `decode` (every slot primed with the prompt
    /// first, so all N only decode), `prefill+decode` (N-1 primed slots decode
    /// while the last one prefills). The leg's run label ends in
    /// `concurrency=<scenario>`. `all` = single, then every concurrent
    /// scenario when the model profile has two slots or more, one campaign.
    #[arg(long, value_parser = ["single", "prefill", "decode", "prefill+decode", "all"])]
    pub concurrency: Option<String>,
    /// Live only: run a versioned benchmark spec: `standard` (the framework's
    /// newest published version), `standard-<X.Y>` (that version: every one
    /// stays installed, in share/benchmarks/specs, the repo's
    /// benchmarks/specs for a tree build) or an INI file of your own. Its prompts (pinned by sha256), passes (temperature,
    /// repetitions, concurrency, model profile keys overridden for the pass) and
    /// output cap, all in one campaign. Every run records the spec's name,
    /// version and sha256; a sweep without it records `spec = custom`, and so
    /// does a file that is not a published version of standard (its runs carry
    /// `spec-derived-from` and `spec-derived-fields = spec-file`).
    ///
    /// --prompt, --prompt-file, --temp, --max-tokens, --concurrency and --reps
    /// beside it replace the spec's value in every run, and so does a --key
    /// that a pass sets: the runs are then custom, derived from the spec.
    #[arg(long)]
    pub spec: Option<String>,
    /// With --spec: run only these of its prompts (file names,
    /// comma-separated), each with the passes that run it. A selection of the
    /// spec's legs, not a change of method: the runs are the spec's, so a new
    /// version can measure just the legs it added.
    #[arg(long, requires = "spec", value_delimiter = ',')]
    pub only: Vec<String>,
    /// Synthetic only: prompt lengths, comma-separated.
    #[arg(long)]
    pub prompt_lens: Option<String>,
    /// Synthetic only: KV depths, comma-separated.
    #[arg(long)]
    pub depths: Option<String>,
    /// Synthetic only: generation length.
    #[arg(long)]
    pub n_gen: Option<i32>,
    /// The bench.db campaign the legs are recorded in (created when new,
    /// added to when it exists). Default: `sweep-<stamp>`.
    #[arg(long)]
    pub campaign: Option<String>,
    /// The question the sweep answers, stored with the campaign. Default: one
    /// spelled from the key, the model profile and the values.
    #[arg(long)]
    pub question: Option<String>,
    /// The bench.db this run's legs are recorded in (created when new,
    /// added to when it exists). Default: settings.ini's BenchDb, else the
    /// working one under the data root. A blank path is refused, not read as
    /// the default.
    #[arg(long)]
    pub db: Option<std::path::PathBuf>,
}

#[derive(Subcommand, Debug)]
pub enum ConfigCmd {
    /// Hand your per-user server.ini and model profiles to the manager service
    /// (files it already has are kept).
    Import,
}

#[derive(Subcommand, Debug)]
pub enum ControlCmd {
    /// Start llama-server.
    Start,
    /// Stop llama-server.
    Stop,
    /// Restart llama-server.
    Restart,
}

#[derive(Subcommand, Debug)]
pub enum ServerCmd {
    /// Print the current server.ini values.
    Show,
    /// Update one or more server.ini fields.
    // Boxed: `ServerSet` carries one Option per server.ini field, so it grows
    // with the schema and has outgrown clippy's enum-variant size threshold
    // against the payload-less `Show`. clap derives `Args` for the inner struct
    // and unwraps the Box itself, so the CLI surface is unchanged.
    Set(Box<ServerSet>),
    /// Show whether llama-server starts when the system starts, or set it
    /// with on or off.
    Boot {
        #[arg(value_enum)]
        state: Option<OnOff>,
    },
}

/// A switch's two positions on the command line.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnOff {
    On,
    Off,
}

#[derive(Args, Debug, Default)]
pub struct ServerSet {
    #[arg(long)]
    pub port: Option<i32>,
    /// Address(es) to listen on (--host): one, or several comma-separated
    /// (llama.cpp v0.5.0+). 0.0.0.0 = all interfaces.
    #[arg(long)]
    pub hostname: Option<String>,
    /// CPU threads for generation. 0 or negative clears the override (auto).
    #[arg(long)]
    pub threads: Option<i32>,
    /// CPU threads for prompt processing. 0 or negative clears the override (auto).
    #[arg(long)]
    pub threads_batch: Option<i32>,
    /// Models kept resident at once. 0 = unlimited; negative clears the key
    /// (llama.cpp default, auto).
    #[arg(long, allow_hyphen_values = true)]
    pub models_max: Option<i32>,
    /// MiB kept free per device; the router unloads its least recently used
    /// models until a new one fits. 0 = off; negative clears the key (llama.cpp
    /// default, also off).
    #[arg(long, allow_hyphen_values = true)]
    pub models_memory_margin: Option<i32>,
    /// The models folder (ModelsDir) of the server profile. Under the manager
    /// the node's folder is `[Node] ModelsDir` in manager.ini, so this flag is
    /// refused there.
    #[arg(long)]
    pub models_dir: Option<String>,
    /// rocBLAS GEMM backend (env ROCBLAS_USE_HIPBLASLT): off = Tensile (the
    /// gfx1201 BF16/F16 workaround), on = hipBLASLt, default = leave the variable
    /// unset. A tri-state word rather than a bool, so `default` can clear it back.
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(["default", "on", "off"]))]
    pub rocblas_use_hipblaslt: Option<String>,
    /// ROCm host memory as GTT (envs HSA_USERPTR_FOR_PAGED_MEM=0 and
    /// HSA_SVM_FOR_PAGED_MEM=0): on = export them, which is what a file with no
    /// line does too; off = export neither, so ROCm's own defaults apply;
    /// default = clear the key back to the commented line. A tri-state word like
    /// the flag above, because the GUI and the web UI both write a bool: the CLI
    /// is the only way back to "no line in the file".
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(["default", "on", "off"]))]
    pub rocm_host_memory_gtt: Option<String>,
    /// AllReduce of split-mode tensor (env GGML_CUDA_ALLREDUCE, CUDA and ROCm
    /// alike): nccl = the collective library, internal = ggml's own, none = the
    /// generic reduction (the one a split mixing CUDA and ROCm loads under),
    /// default = leave the variable unset.
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(["default", "nccl", "internal", "none"]))]
    pub cuda_allreduce: Option<String>,
    #[arg(
        long,
        help = "Bootstrap interface of RCCL/NCCL (env NCCL_SOCKET_IFNAME), exported with --cuda-allreduce nccl or default; empty = lo."
    )]
    pub nccl_socket_ifname: Option<String>,
    /// Export GGML_CUDA_DISABLE_GRAPHS=1 (no CUDA/HIP graphs; diagnostic, slower
    /// decode). false = leave the variable unset.
    #[arg(long)]
    pub cuda_disable_graphs: Option<bool>,
    /// Export LLAMA_ATTN_ROT_DISABLE=1 (no Hadamard rotation of a quantized KV
    /// cache). false = leave the variable unset.
    #[arg(long)]
    pub attn_rot_disable: Option<bool>,
    /// Export ROCP_TOOL_ATTACH=1 (lets rocprofv3 --attach trace the running
    /// server). false = leave the variable unset.
    #[arg(long)]
    pub rocprof_attach: Option<bool>,
    /// Serve the built-in chat UI. false = launch with --no-ui (the API keeps
    /// working). true = on, llama.cpp's default.
    #[arg(long)]
    pub webui: Option<bool>,
    /// Enable the web UI's MCP CORS proxy (--webui-mcp-proxy). true = on.
    /// Not passed while --webui is false; the value is kept.
    #[arg(long)]
    pub webui_mcp_proxy: Option<bool>,
    /// llama-server log verbosity threshold (-lv / --log-verbosity): 0 output,
    /// 1 error, 2 warning, 3 info, 4 trace, 5 debug.
    #[arg(long)]
    pub log_verbosity: Option<i32>,
    /// Snapshot each loaded model's KV cache when the server stops and restore
    /// the newest one on the next start (--slot-save-path). true = on.
    #[arg(long)]
    pub save_state_on_shutdown: Option<bool>,
    /// Folder for those snapshots (one file per model, sized by the conversation it holds).
    /// Empty = the default under the user's runtime root.
    #[arg(long)]
    pub state_dir: Option<String>,
    /// Override the integration base URL (opencode.json + Claude Code). Empty = auto.
    #[arg(long)]
    pub opencode_base_url: Option<String>,
    /// API key for the integration provider. Empty = none.
    #[arg(long)]
    pub opencode_api_key: Option<String>,
}

impl ServerSet {
    /// Copy every provided flag into `cfg`, applying each field's clearing rule
    /// (see the per-field docs above): a `None` flag leaves the field untouched;
    /// non-positive thread/reuse values clear the override; a blank string
    /// unsets any optional string field (`opt_nonblank`, matching `load()`).
    /// The single, unit-tested home for `server set`'s field mapping; keep it
    /// in lockstep with the `ServerConfig` schema.
    fn apply(&self, cfg: &mut server_cfg::ServerConfig) {
        if let Some(p) = self.port {
            cfg.port = Some(p);
        }
        if let Some(h) = &self.hostname {
            cfg.hostname = server_cfg::opt_nonblank(Some(h.clone()));
        }
        if let Some(t) = self.threads {
            cfg.threads = if t > 0 { Some(t) } else { None };
        }
        if let Some(tb) = self.threads_batch {
            cfg.threads_batch = if tb > 0 { Some(tb) } else { None };
        }
        if let Some(m) = self.models_max {
            cfg.models_max = if m >= 0 { Some(m) } else { None };
        }
        if let Some(m) = self.models_memory_margin {
            cfg.models_memory_margin = if m >= 0 { Some(m) } else { None };
        }
        if let Some(d) = &self.models_dir {
            cfg.models_dir = server_cfg::opt_nonblank(Some(d.clone()));
        }
        // The tri-state's clearing rule: `default` is how the CLI reaches the
        // unset state (a bool flag could only ever set one of the other two).
        // clap's PossibleValuesParser already refused anything else.
        if let Some(hb) = &self.rocblas_use_hipblaslt {
            cfg.rocblas_use_hipblaslt = crate::model_profiles::tri_bool(hb);
        }
        // The GTT switch, same rule: `default` leaves the key out of the file,
        // which the launch reads as the on state. The GUI and the web UI write a
        // bool, so this is the only way back to no line.
        if let Some(g) = &self.rocm_host_memory_gtt {
            cfg.rocm_host_memory_gtt = crate::model_profiles::tri_bool(g);
        }
        // Same clearing rule: `default` normalizes to None, the unset state.
        if let Some(ar) = &self.cuda_allreduce {
            cfg.cuda_allreduce = server_cfg::normalize_allreduce(ar).map(str::to_string);
        }
        // The name lands trimmed; blank or all spaces clears it back to the
        // commented line, as `--state-dir ""` does.
        if let Some(name) = &self.nccl_socket_ifname {
            cfg.nccl_socket_ifname = server_cfg::opt_nonblank(Some(name.trim().to_string()));
        }
        if let Some(g) = self.cuda_disable_graphs {
            cfg.cuda_disable_graphs = g;
        }
        if let Some(r) = self.attn_rot_disable {
            cfg.attn_rot_disable = r;
        }
        if let Some(a) = self.rocprof_attach {
            cfg.rocprof_attach = a;
        }
        if let Some(u) = self.webui {
            cfg.webui = Some(u);
        }
        if let Some(w) = self.webui_mcp_proxy {
            cfg.webui_mcp_proxy = Some(w);
        }
        if let Some(lv) = self.log_verbosity {
            cfg.log_verbosity = Some(lv);
        }
        if let Some(v) = self.save_state_on_shutdown {
            cfg.save_state_on_shutdown = Some(v);
        }
        if let Some(dir) = &self.state_dir {
            cfg.state_dir = server_cfg::opt_nonblank(Some(dir.clone()));
        }
        if let Some(url) = &self.opencode_base_url {
            cfg.opencode_base_url = server_cfg::opt_nonblank(Some(url.clone()));
        }
        if let Some(key) = &self.opencode_api_key {
            cfg.opencode_api_key = server_cfg::opt_nonblank(Some(key.clone()));
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum ModelProfileCmd {
    /// List model profile ids and the resolved model path for each, switched-off
    /// ones included (marked).
    List,
    /// Dump one model profile as INI.
    Show { id: String },
    /// Delete a model profile section; with --delete-files, the model files it links
    /// too. Without that flag every file stays on disk.
    Delete {
        id: String,
        /// Also delete these files the model profile links, when they are on disk:
        /// `all`, or a comma-separated list of `model` (every shard of a split
        /// model), `mmproj` and `draft`. The folders a Hugging Face download
        /// leaves empty under ModelsDir's models / mmprojs / mtps / dflashs go
        /// too; nothing outside them, and never a folder with content. A file
        /// another model profile references (in the model profile pool) is
        /// refused, before anything is deleted, unless --even-if-shared.
        #[arg(long, value_name = "WHICH", value_delimiter = ',')]
        delete_files: Vec<FileKind>,
        /// Delete a picked file even when another model profile references it (that
        /// profile then points at a missing file).
        #[arg(long, requires = "delete_files")]
        even_if_shared: bool,
    },
    /// Switch a model profile on: move it back into models.ini, so llama-server
    /// offers it again (after a restart). The switch is live only where the
    /// configurator runs llama-server itself (macOS).
    ///
    /// Under the manager this answers `model-profile-switch-retired` (IP7f): the
    /// pool is one file, and a model profile is on when an instance profile's
    /// entry lists it, so it is kept out of a run with `pai instance-profile
    /// remove`.
    Enable { id: String },
    /// Switch a model profile off: park it in models.ini.disabled, unchanged, where
    /// llama-server no longer sees it. The switch is live only where the
    /// configurator runs llama-server itself (macOS).
    ///
    /// Under the manager this answers `model-profile-switch-retired`, as on Enable.
    Disable { id: String },
    /// Download a GGUF from Hugging Face with llama.cpp's own downloader and
    /// create a model profile for it. Lists the repo's quantizations first; the files
    /// land in ModelsDir's models / mmprojs / mtps / dflashs subfolders.
    ///
    /// Given words instead of a repository (`"qwen3 8b"`), it SEARCHES: one
    /// row per GGUF repository, most downloaded first, with its downloads and
    /// the quantizations it offers, and exits; run it again with the chosen
    /// `org/repo`.
    Download(Box<ModelProfileDownload>),
    /// Fit a local GGUF file on this machine: read its headers and print the
    /// placement the download's estimate would give it (the device list, the
    /// tensor split, the context, and the note saying they are an estimate to
    /// tune). Nothing is saved; the advice goes into an instance profile's
    /// entry with `pai instance-profile placement`.
    Fit {
        /// The GGUF file to fit: the first shard, for a split model.
        path: std::path::PathBuf,
    },
}

/// Which linked files `model-profile delete --delete-files` takes (`linked_files::Role`).
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// Every file the model profile links.
    All,
    /// The GGUF model, every shard of a split one.
    Model,
    /// The multimodal projector.
    Mmproj,
    /// The speculative drafter (`model-draft`: MTP, DFlash or DSpark).
    Draft,
}

impl FileKind {
    fn covers(self, role: crate::linked_files::Role) -> bool {
        use crate::linked_files::Role;
        matches!(
            (self, role),
            (FileKind::All, _)
                | (FileKind::Model, Role::Model)
                | (FileKind::Mmproj, Role::Mmproj)
                | (FileKind::Draft, Role::Draft)
        )
    }
}

/// The entries of `linked` that `which` asks for, in `linked`'s order.
fn pick_files(
    linked: &[crate::linked_files::LinkedFile],
    which: &[FileKind],
) -> Vec<crate::linked_files::LinkedFile> {
    linked
        .iter()
        .filter(|f| which.iter().any(|k| k.covers(f.role)))
        .cloned()
        .collect()
}

/// The refusal `model-profile delete` stops on when a picked file is in use, naming
/// each such file and the model profiles holding it; `None` when nothing is shared.
fn shared_refusal(chosen: &[crate::linked_files::LinkedFile]) -> Option<String> {
    let shared: Vec<String> = chosen
        .iter()
        .filter(|f| f.in_use())
        .map(|f| {
            let ids: Vec<String> = f.used_by.iter().map(|id| format!("[{id}]")).collect();
            strings::fill("file-used-by", &[&f.path.display(), &ids.join(", ")])
        })
        .collect();
    (!shared.is_empty()).then(|| strings::fill("nothing-deleted-shared", &[&shared.join("; ")]))
}

#[derive(Args, Debug)]
pub struct ModelProfileDownload {
    /// `org/repo`, `org/repo:QUANT`, the repo's huggingface.co URL, or words
    /// to search for (`"qwen3 8b"`: anything that is not a repository spec).
    pub spec: String,
    /// Search even when the text would parse as a repository (`unsloth/Qwen3`
    /// is a valid repo id; with --search it is a search for those words).
    #[arg(long)]
    pub search: bool,
    /// How many repositories a search prints.
    #[arg(long, default_value_t = crate::hf::SEARCH_LIMIT, value_name = "N")]
    pub limit: usize,
    /// Only list the quantizations (size, sidecars) and exit.
    #[arg(long)]
    pub list: bool,
    /// The quantization to fetch, by tag (`Q4_K_M`) or by its file path in the
    /// repo. Default: the spec's tag, else llama.cpp's own pick (Q4_K_M, then
    /// Q8_0, then the first).
    #[arg(long)]
    pub quant: Option<String>,
    /// Skip the multimodal projector even when the repo has one.
    #[arg(long)]
    pub no_mmproj: bool,
    /// Also fetch a speculative drafter: mtp, dflash or dspark.
    #[arg(long, value_name = "KIND")]
    pub draft: Option<String>,
    /// The model profile's name. Default: derived from the model's file name.
    #[arg(long)]
    pub id: Option<String>,
    /// Add the model to this instance profile and save the fit's placement
    /// into its entry `[<profile>/<id>]`; left out, the placement is printed
    /// as advice, and the entry is filled by `pai instance-profile placement`.
    #[arg(long, value_name = "PROFILE")]
    pub instance_profile: Option<String>,
}

/// The instance profiles of the manager's pool (`instance-profiles.ini`), the
/// file the configurator and the web UI share. Every verb asks the manager:
/// `Direct` has no manager and no pool, so each one answers there that no
/// manager is there. A verb that writes the pool answers which instances the
/// new text re-renders, and every one of those is printed.
#[derive(Subcommand, Debug)]
pub enum InstanceProfileCmd {
    /// The pool: each profile, the server profile it reads and the model
    /// profiles it lists.
    List,
    /// One profile as the pool has it: its section and its entry sections.
    Show {
        #[arg(value_name = "PROFILE")]
        id: String,
    },
    /// Add a profile: `--server` names the server profile it reads, `--from`
    /// makes it a copy of an instance profile that is there (CP2). Exactly one
    /// of the two, as one create takes one source.
    Create {
        #[arg(value_name = "NAME")]
        id: String,
        /// The engine's server profile the instance reads.
        #[arg(
            long,
            value_name = "PROFILE",
            required_unless_present = "from",
            conflicts_with = "from"
        )]
        server: Option<String>,
        /// The instance profile to copy: its server profile and every model
        /// with its entry.
        #[arg(long, value_name = "PROFILE", required_unless_present = "server")]
        from: Option<String>,
        /// One of the source's model profiles for the copy to carry: repeat
        /// for each, by name or id. Left out, the copy carries every entry
        /// (S20b).
        #[arg(long, value_name = "PROFILE", requires = "from")]
        model_profile: Vec<String>,
    },
    /// Remove a profile. The manager refuses one an instance runs.
    Delete {
        #[arg(value_name = "PROFILE")]
        id: String,
    },
    /// Point a profile at another server profile.
    Server {
        #[arg(value_name = "PROFILE")]
        id: String,
        /// The engine's server profile to read.
        server: String,
    },
    /// Give a profile a Shadow of a model profile, with an entry and no key.
    /// With the source pair it copies that entry's keys instead (S17d).
    Add {
        profile: String,
        model: String,
        /// The Shadow's name (STEP 31). Without it the model profile's served
        /// name, or the first free `_cpNN` of it.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
        /// The instance profile whose entry the add copies.
        #[arg(long, value_name = "PROFILE", requires = "from_model")]
        from_profile: Option<String>,
        /// The model profile of the source entry.
        #[arg(long, value_name = "MODEL", requires = "from_profile")]
        from_model: Option<String>,
    },
    /// Take a model profile out of a profile, its entry with it.
    Remove { profile: String, model: String },
    /// Edit the keys of a profile's entry for one model profile. The entry is
    /// read, changed and sent whole, so a pool that moved under the command is
    /// refused rather than overwritten.
    Placement {
        profile: String,
        model: String,
        /// A key of the entry and its value: `n-gpu-layers=20` writes it,
        /// `tensor-split=` takes it out. `same-as=<model profile id>` changes
        /// the entry's model profile, keeping its name and other keys.
        #[arg(value_name = "KEY=VALUE")]
        changes: Vec<String>,
    },
}

/// The instances of the manager's record (`instances.ini`), one section per
/// instance. The record is the manager's, so every verb asks it: `Direct` has
/// no record and answers there that no manager is there. A verb that writes
/// answers which instances the new record re-renders, and every one of those
/// is printed.
#[derive(Subcommand, Debug)]
pub enum InstanceCmd {
    /// Every instance: its label, the instance profile it runs, its address,
    /// whether it is running, and the record's states.
    List,
    /// Point an instance at another instance profile.
    Profile {
        #[arg(value_name = "INSTANCE")]
        id: String,
        #[arg(value_name = "PROFILE")]
        profile: String,
    },
    /// Set an instance's address. The halves left out stay as the record has
    /// them.
    // The args struct, so clap can require one of the flags and refuse a host
    // given and cleared at once (IP7e).
    Address(InstanceAddress),
    /// Set an instance's exclusive group; no word removes it.
    Group {
        #[arg(value_name = "INSTANCE")]
        id: String,
        #[arg(value_name = "GROUP")]
        group: Option<String>,
    },
    /// Say whether the gateway may start the instance.
    GatewayStart {
        #[arg(value_name = "INSTANCE")]
        id: String,
        #[arg(value_enum)]
        state: OnOff,
    },
}

#[derive(Args, Debug)]
#[command(group(
    clap::ArgGroup::new("what").required(true).multiple(true).args(["host", "clear_host", "port", "dynamic_port"])
))]
pub struct InstanceAddress {
    /// The instance.
    #[arg(value_name = "INSTANCE")]
    pub id: String,
    /// Address(es) to listen on: one, or several comma-separated. 0.0.0.0 =
    /// all interfaces.
    #[arg(long, conflicts_with = "clear_host")]
    pub host: Option<String>,
    /// Take the address's host away, leaving the port.
    #[arg(long)]
    pub clear_host: bool,
    /// The port to listen on.
    #[arg(long)]
    pub port: Option<u16>,
    /// The bind choice: `all`, `localhost`, or interface names separated by
    /// commas (BL5). With `--port` or `--dynamic-port`, it writes the
    /// instance's address as the choice.
    #[arg(long, conflicts_with_all = ["host", "clear_host"])]
    pub bind: Option<String>,
    /// Draw the port from the node's engine port range, the manager keeping
    /// it; a flag of a bind choice.
    #[arg(long, requires = "bind", conflicts_with = "port")]
    pub dynamic_port: bool,
}

// ── Dispatch & rendering ─────────────────────────────────────────────────

pub fn run(cli: Cli) -> Result<()> {
    choose_instance(&cli)?;
    let out = run_command(cli.command);
    server_control::choose_instance(None);
    out
}

/// Whether `command` acts on one instance (V3b): its llama-server, its profile
/// file or its state. The pools, the instance verbs (which name their own),
/// the import, the web UI and the bench queries act on none.
fn acts_on_instance(command: &Command) -> bool {
    matches!(
        command,
        Command::Server(_) | Command::Control(_) | Command::Bench(BenchCmd::Run(_))
    )
}

/// Choose the instance a command acts on (V3b): `--instance` names it, else the
/// record's only instance, else `default`, else the error and nothing is done.
/// A record that cannot be read leaves `default`, unless a name was given.
fn choose_instance(cli: &Cli) -> Result<()> {
    if !acts_on_instance(&cli.command) {
        return Ok(());
    }
    let b = server_control::backend();
    if matches!(b, server_control::Backend::Direct) {
        if cli.instance.is_some() {
            return Err(anyhow::anyhow!(strings::t("instance-direct-refused")));
        }
        return Ok(());
    }
    match (b.instances(), cli.instance.as_deref()) {
        (Ok(list), given) => {
            let id = server_control::resolve_instance(given, &list).map_err(anyhow::Error::msg)?;
            server_control::choose_instance(Some(id));
        }
        (Err(e), Some(_)) => return Err(refused(e)),
        (Err(_), None) => {}
    }
    Ok(())
}

fn run_command(command: Command) -> Result<()> {
    match command {
        Command::Server(c) => run_server(c),
        Command::ModelProfile(c) => run_model_profile(c),
        Command::InstanceProfile(c) => run_instance_profile(c),
        Command::Instance(c) => run_instance(c),
        Command::Control(c) => run_control(c),
        Command::Bench(c) => run_bench(c),
        Command::Config(c) => run_config(c),
        Command::Key(c) => run_key(c),
        Command::Gateway { on_off } => run_gateway(on_off),
        Command::Node(c) => run_node(c),
        Command::Strata(c) => run_strata(c),
        Command::Web => crate::web::run_web(),
    }
}

/// The `key` verbs (GW2c): the manager makes, lists and deletes the keys.
fn run_key(c: KeyCmd) -> Result<()> {
    use std::io::Write as _;
    let b = server_control::backend();
    match c {
        KeyCmd::Create { name } => {
            let key = b.create_api_key(&name).map_err(refused)?;
            // The text alone on its line; a failed write loses the key, and the
            // error says so, naming the id to delete.
            let text = key.as_str();
            let id = pai_core::api_keys::key_id(text).unwrap_or_default();
            if let Err(e) = writeln!(std::io::stdout(), "{text}") {
                anyhow::bail!(strings::fill("key-print-failed", &[&e, &id]));
            }
            eprintln!("{}", strings::fill("key-created-note", &[&id]));
            Ok(())
        }
        KeyCmd::List => {
            let rows = b.list_api_keys().map_err(refused)?;
            if rows.is_empty() {
                println!("{}", strings::t("key-list-empty"));
            }
            for row in rows {
                let when = bench::stamp_human(row.created.max(0) as u64);
                println!("{}  {}  {}  {}", row.id, row.name, when, row.created_by);
            }
            Ok(())
        }
        KeyCmd::Delete { id } => {
            b.delete_api_key(&id).map_err(refused)?;
            println!("{}", strings::fill("key-deleted", &[&id]));
            // NK3: the gateway read back after the delete, for the warning. A
            // read that fails prints nothing and never fails the delete.
            if let Ok(reply) = b.node_settings() {
                warn_gateway_open(&reply.gateway);
            }
            Ok(())
        }
    }
}

/// The `gateway` verb (NS7b): the gateway's on/off switch through the
/// manager's `SetGatewayEnabled`, the new state printed once after it, read
/// back through the same manager. A word that is neither `on` nor `off` is
/// refused before the manager is asked; a refusal of the manager (the gateway
/// not installed, a caller without the right) is the command's error, with the
/// cli.toml text of the key ([`refused`]).
fn run_gateway(on_off: Option<String>) -> Result<()> {
    let on = match on_off.as_deref() {
        Some("on") => true,
        Some("off") => false,
        _ => bail!("{}", strings::t("gateway-needs-on-or-off")),
    };
    let b = server_control::backend();
    b.set_gateway_enabled(on).map_err(refused)?;
    let reply = b.node_settings().map_err(refused)?;
    println!(
        "{}",
        strings::fill("gateway-switch-state", &[&reply.gateway.state])
    );
    // NK3: the read-back the state line just printed, for the warning.
    warn_gateway_open(&reply.gateway);
    Ok(())
}

/// NK3 (ARCHITECTURE.md "Telling the user"): the one line the gateway open to
/// the network with no key carries, printed once after the command's own line,
/// exactly when the unit is enabled and `open` is `"network"`.
fn warn_gateway_open(g: &pai_core::client::GatewayUnit) {
    if g.enabled && g.open == "network" {
        println!("{}", strings::t("gateway-open-network"));
    }
}

/// The `node` verbs (NS4b): the framework's own settings, the manager's.
fn run_node(c: NodeCmd) -> Result<()> {
    let b = server_control::backend();
    match c {
        NodeCmd::Show => run_node_show(b),
        NodeCmd::Set(a) => run_node_set(b, a),
        NodeCmd::Interfaces => run_node_interfaces(b),
    }
}

/// `pai node show`: each setting as the node uses it (the effective value, the
/// file's value where no effective one is, `-` where there is none, and the
/// file's refusal when the file's value is refused), a listen row holding a
/// bind printing its bind, its port and its urls instead (BL5n), then the
/// gateway's installed, enabled and state, one line, then the gateway's
/// figures in use, one line each, only while the gateway row is there (GQ4).
fn run_node_show(b: &server_control::Backend) -> Result<()> {
    let reply = b.node_settings().map_err(refused)?;
    for row in &reply.settings {
        // BL5n: the choice of a listen row, literal data, no strings key;
        // a bind with no url prints `-`, as the other rows print it for no value.
        if let (Some(bind), Some(port)) = (row.bind.as_deref(), row.port) {
            let urls = if row.urls.is_empty() {
                "-".to_string()
            } else {
                row.urls.join(", ")
            };
            println!("{}  {} :{}  {}", row.name, bind, port, urls);
            continue;
        }
        let in_use = row
            .effective
            .as_deref()
            .or(row.value.as_deref())
            .unwrap_or("-");
        let mut cells = vec![row.name.as_str(), in_use];
        let reason = row.reason.as_ref().map(|r| reason_text(&r.key, &r.args));
        if let Some(reason) = &reason {
            cells.push(reason.as_str());
        }
        println!("{}", cells.join("  "));
    }
    let g = &reply.gateway;
    let installed = if g.installed {
        strings::t("node-gateway-installed")
    } else {
        strings::t("node-gateway-not-installed")
    };
    let enabled = if g.enabled {
        strings::t("node-gateway-enabled")
    } else {
        strings::t("node-gateway-not-enabled")
    };
    println!(
        "{}",
        reason_text(
            "node-show-gateway",
            &[installed, enabled, g.state.clone(), g.open.clone()]
        )
    );
    // GQ4: the gateway's figures in use, one line each, only while the
    // gateway row is there (a node without the gateway has no figures).
    if let Some(figures) = &reply.gateway_row {
        println!(
            "{}",
            strings::fill(
                "node-show-gateway-in-flight",
                &[&figures.in_flight.effective]
            )
        );
        println!(
            "{}",
            strings::fill(
                "node-show-gateway-queue-length",
                &[&figures.queue_length.effective]
            )
        );
        println!(
            "{}",
            strings::fill(
                "node-show-gateway-queue-wait",
                &[&figures.queue_wait.effective]
            )
        );
        println!(
            "{}",
            strings::fill(
                "node-show-gateway-body-size",
                &[&figures.body_size.effective]
            )
        );
        println!(
            "{}",
            strings::fill(
                "node-show-gateway-affinity-ttl",
                &[&figures.affinity_ttl.effective]
            )
        );
        // GQ7b: the keepalive switch and its three figures, one line each.
        let switch = if figures.keepalive.effective {
            strings::t("node-show-gateway-keepalive-on")
        } else {
            strings::t("node-show-gateway-keepalive-off")
        };
        println!(
            "{}",
            strings::fill("node-show-gateway-keepalive", &[&switch])
        );
        println!(
            "{}",
            strings::fill(
                "node-show-gateway-keepalive-idle",
                &[&figures.keepalive_idle.effective]
            )
        );
        println!(
            "{}",
            strings::fill(
                "node-show-gateway-keepalive-interval",
                &[&figures.keepalive_interval.effective]
            )
        );
        println!(
            "{}",
            strings::fill(
                "node-show-gateway-keepalive-count",
                &[&figures.keepalive_count.effective]
            )
        );
        // The switching figures, each with its default.
        for ((.., line), (key, figure)) in SWITCH_FLAGS.iter().zip(
            pai_core::gateway_cfg::SWITCH_KEYS
                .iter()
                .zip(&figures.switch),
        ) {
            println!(
                "{}",
                strings::fill(line, &[&figure.effective, &key.default])
            );
        }
    }
    Ok(())
}

/// `pai node set`: the setting's own runner, each reading the row it writes
/// first. A listen setting's save that writes a value (the bind form or the
/// literal form with one) sends the row's revision as `expected` (BL5s), the
/// removal and the plain settings the line the node holds, so the manager
/// refuses (`Changed`) a file that moved under the read; an unset line is the
/// empty text. An empty value removes the line. The write is the command's
/// only answer: no line on success, a refusal of the value as its `cli.toml`
/// text; except a `web.listen` that moved, which prints the restart notice and
/// the new address's url (NS5c): the literal's, or the bind choice's first
/// address on this machine (BL5), the notice only when the choice or the port
/// moved (BL5s); and a `gateway` write (GQ4), which prints the restart line
/// when the gateway was active and the flags change something the CLI can see
/// (GQ4b), and NK3's warning read back as `gateway-listen` does.
fn run_node_set(b: &server_control::Backend, a: NodeSet) -> Result<()> {
    match a.setting {
        NodeSetting::Gateway(v) => run_node_set_gateway(b, v),
        NodeSetting::GatewayListen(v) => run_node_set_gateway_listen(b, v),
        NodeSetting::WebListen(v) => run_node_set_web_listen(b, v),
        NodeSetting::EnginePorts { value } => run_node_set_line(b, "node.engine-ports", &value),
        NodeSetting::ModelsDir { value } => run_node_set_line(b, "node.models-dir", &value),
        NodeSetting::SessionIdle { value } => {
            let value = if value == "default" { "" } else { &value };
            run_node_set_line(b, "web.session-idle", value)
        }
    }
}

/// `pai node set engine-ports | models-dir | session-idle` (NS4b, NS6b): the line as written,
/// the line the node holds as `expected`, so the manager refuses (`Changed`) a
/// file that moved under the read; an unset line is the empty text.
fn run_node_set_line(b: &server_control::Backend, key: &str, value: &str) -> Result<()> {
    let reply = b.node_settings().map_err(refused)?;
    let row = reply.settings.into_iter().find(|row| row.name == key);
    let current = row.and_then(|row| row.value).unwrap_or_default();
    b.set_node_setting(key, value, &current).map_err(refused)?;
    Ok(())
}

/// `pai node set gateway` (GQ4, ARCHITECTURE.md "Today's `gateway.listen`
/// writers"): one `gateway` write, the flags given as the value's members and
/// the `gateway` row's section revision as `expected`, then [`write_gateway`]'s
/// lines.
fn run_node_set_gateway(b: &server_control::Backend, a: GatewayValue) -> Result<()> {
    let reply = b.node_settings().map_err(refused)?;
    let value = gateway_value(&a);
    let changed = gateway_flags_change_something(&reply, &a);
    write_gateway(b, &reply, &value, changed)
}

/// `pai node set gateway-listen` (NS4b, GQ4): the bind form is the same
/// `gateway` write `pai node set gateway` sends, with the two address fields
/// and the `gateway` row's revision; the literal form stays as it is (BL2):
/// `gateway.listen`, the value as written, the row's revision as `expected`
/// for a written value and the line the node holds for the removal.
fn run_node_set_gateway_listen(b: &server_control::Backend, a: ListenValue) -> Result<()> {
    let reply = b.node_settings().map_err(refused)?;
    if let (Some(bind), Some(port)) = (&a.bind, a.port) {
        // The address alone: the two fields, the flags left out of the value.
        let flags = GatewayValue {
            bind: Some(bind.clone()),
            port: Some(port),
            ..GatewayValue::default()
        };
        let value = gateway_value(&flags);
        let changed = gateway_flags_change_something(&reply, &flags);
        return write_gateway(b, &reply, &value, changed);
    }
    let row = reply
        .settings
        .into_iter()
        .find(|row| row.name == "gateway.listen");
    // The line the node holds: the `expected` of the removal.
    let current = row
        .as_ref()
        .and_then(|row| row.value.clone())
        .unwrap_or_default();
    let value = a.value.unwrap_or_default();
    // The `expected` the save sends (BL5s, brief 66 section 0 P1): a written
    // value sends the row's revision, the text the manager's `setting_revision`
    // answers; the removal (the empty value) keeps the line the node holds
    // (NS4b), and a row without a revision keeps the line too.
    let expected = if !value.is_empty() {
        row.as_ref()
            .and_then(|row| row.revision.clone())
            .unwrap_or(current.clone())
    } else {
        current.clone()
    };
    b.set_node_setting("gateway.listen", &value, &expected)
        .map_err(refused)?;
    // NK3: the warning follows the state the command leaves, not what it
    // changed: the reply read at the start says whether a read-back can warn;
    // a read that fails prints nothing and never fails the write.
    if reply.gateway.enabled {
        if let Ok(read) = b.node_settings() {
            warn_gateway_open(&read.gateway);
        }
    }
    Ok(())
}

/// The one `gateway` write (GQ2b, GQ4) and what follows it: the value as
/// written, the `gateway` row's section revision as `expected` (no row, no
/// revision, is the empty text, and the manager answers the gateway's absence
/// before it judges the revision); then the restart line when the gateway was
/// active AND the flags change something the CLI can see (GQ4b: an unchanged
/// write restarts nothing, the value sent in every case, the manager judging
/// it), and NK3's warning read back, as `gateway-listen` does. The reply read
/// at the start says whether the gateway was active and whether a read-back
/// can warn; a read that fails prints nothing and never fails the write.
fn write_gateway(
    b: &server_control::Backend,
    reply: &pai_core::client::NodeSettingsReply,
    value: &str,
    changed: bool,
) -> Result<()> {
    let expected = reply
        .gateway_row
        .as_ref()
        .map(|row| row.revision.clone())
        .unwrap_or_default();
    b.set_node_setting(pai_core::node_settings::GATEWAY, value, &expected)
        .map_err(refused)?;
    if reply.gateway.state == "active" && changed {
        println!("{}", strings::t("node-set-gateway-restarted"));
    }
    if reply.gateway.enabled {
        if let Ok(read) = b.node_settings() {
            warn_gateway_open(&read.gateway);
        }
    }
    Ok(())
}

/// The `gateway` value the write sends (GQ4, GW5c, GQ7b): one JSON text, the
/// members in the order bind, port, inFlight, queueLength, queueWait,
/// bodySize, affinityTtl, keepalive, keepaliveIdle, keepaliveInterval,
/// keepaliveCount, then the switching figures, only the flags given, a figure's `default` as `null` and
/// the switch's `default` as `null` (no
/// serde_json in this crate:
/// the text is built by hand as the bind form builds it, the bind text
/// escaped). The address comes as one choice (BL2), so its two members go
/// together.
fn gateway_value(a: &GatewayValue) -> String {
    let mut members: Vec<String> = Vec::new();
    if let (Some(bind), Some(port)) = (a.bind.as_deref(), a.port) {
        members.push(format!("\"bind\":\"{}\"", json_escape(bind)));
        members.push(format!("\"port\":{port}"));
    }
    let figure = |members: &mut Vec<String>, name: &str, flag: Option<FigureFlag>| {
        let value = match flag {
            Some(FigureFlag::Number(n)) => n.to_string(),
            Some(FigureFlag::Default) => "null".to_string(),
            None => return,
        };
        members.push(format!("\"{name}\":{value}"));
    };
    for (name, flag) in [
        ("inFlight", a.in_flight),
        ("queueLength", a.queue_length),
        ("queueWait", a.queue_wait),
        ("bodySize", a.body_size),
        ("affinityTtl", a.affinity_ttl),
    ] {
        figure(&mut members, name, flag);
    }
    // The switch (GQ7b), after the figures' TTL: its word `true`, `false` or
    // `null`.
    if let Some(switch) = a.keepalive {
        let value = match switch {
            SwitchFlag::On => "true",
            SwitchFlag::Off => "false",
            SwitchFlag::Default => "null",
        };
        members.push(format!("\"keepalive\":{value}"));
    }
    for (name, flag) in [
        ("keepaliveIdle", a.keepalive_idle),
        ("keepaliveInterval", a.keepalive_interval),
        ("keepaliveCount", a.keepalive_count),
    ] {
        figure(&mut members, name, flag);
    }
    for (key, flag) in pai_core::gateway_cfg::SWITCH_KEYS.iter().zip(a.switch.0) {
        figure(&mut members, key.member, flag);
    }
    format!("{{{}}}", members.join(","))
}

/// Whether the flags given change anything the CLI can see (GQ4b), so the
/// write restarts an active gateway: each figure against the `gateway` row's
/// saved `value` ([`figure_changed`]), the switch against the row's saved
/// boolean ([`switch_changed`]), the switching figures never (the gateway takes
/// them without a restart), the address against the
/// `gateway.listen` row's saved `bind` and `port`, a row with none counting as
/// a change (as the BL5s web.listen moved check reads it). The value is sent
/// in every case; the manager judges it.
fn gateway_flags_change_something(
    reply: &pai_core::client::NodeSettingsReply,
    a: &GatewayValue,
) -> bool {
    if let (Some(bind), Some(port)) = (a.bind.as_deref(), a.port) {
        // The address: the `gateway.listen` row holds the saved choice as its
        // canonical text and the saved port; a choice the manager would refuse
        // counts as a change.
        match reply
            .settings
            .iter()
            .find(|row| row.name == "gateway.listen")
        {
            Some(row) => {
                let moved = match pai_core::bind::parse(bind) {
                    Ok(choice) => {
                        pai_core::bind::canonical(&choice) != row.bind.as_deref().unwrap_or("")
                            || row.port != Some(port)
                    }
                    Err(_) => true,
                };
                if moved {
                    return true;
                }
            }
            None => return true,
        }
    }
    let figures = match &reply.gateway_row {
        Some(figures) => figures,
        // No row, no saved figure to compare with: a figure given is a change.
        None => {
            return a.in_flight.is_some()
                || a.queue_length.is_some()
                || a.queue_wait.is_some()
                || a.body_size.is_some()
                || a.affinity_ttl.is_some()
                || a.keepalive.is_some()
                || a.keepalive_idle.is_some()
                || a.keepalive_interval.is_some()
                || a.keepalive_count.is_some()
        }
    };
    figure_changed(a.in_flight, &figures.in_flight)
        || figure_changed(a.queue_length, &figures.queue_length)
        || figure_changed(a.queue_wait, &figures.queue_wait)
        || figure_changed(a.body_size, &figures.body_size)
        || figure_changed(a.affinity_ttl, &figures.affinity_ttl)
        || switch_changed(a.keepalive, &figures.keepalive, figures.reason.as_ref())
        || figure_changed(a.keepalive_idle, &figures.keepalive_idle)
        || figure_changed(a.keepalive_interval, &figures.keepalive_interval)
        || figure_changed(a.keepalive_count, &figures.keepalive_count)
}

/// Whether one figure flag changes the figure's saved `value` (GQ4b):
/// `default` equals no saved line, a number equals the same saved text.
fn figure_changed(given: Option<FigureFlag>, saved: &pai_core::node_settings::Figure) -> bool {
    match given {
        Some(FigureFlag::Number(n)) => match &saved.value {
            Some(text) => *text != n.to_string(),
            None => true,
        },
        Some(FigureFlag::Default) => saved.value.is_some(),
        None => false,
    }
}

/// Whether the switch flag changes the switch's saved `value` (GQ7b):
/// `default` equals no saved line, unless the read refused the line (its
/// reason naming the switch's key), which the write removes too; `on` the
/// saved line `true`, `off` the saved line `false`.
fn switch_changed(
    given: Option<SwitchFlag>,
    saved: &pai_core::node_settings::FlagFigure,
    reason: Option<&pai_core::client::Reason>,
) -> bool {
    match given {
        Some(SwitchFlag::On) => saved.value != Some(true),
        Some(SwitchFlag::Off) => saved.value != Some(false),
        Some(SwitchFlag::Default) => {
            saved.value.is_some() || reason.is_some_and(|r| r.key == "gateway-keepalive-invalid")
        }
        None => false,
    }
}

/// `pai node set web-listen` (NS5c, BL5s): the value as the bind form builds
/// it or the literal as written, the row's revision as `expected` for a
/// written value and the line the node holds for the removal, then the restart
/// notice and the new address's url when the address moved.
fn run_node_set_web_listen(b: &server_control::Backend, a: ListenValue) -> Result<()> {
    let reply = b.node_settings().map_err(refused)?;
    let row = reply
        .settings
        .into_iter()
        .find(|row| row.name == "web.listen");
    // The line the node holds: what a written value is compared with for the
    // restart notice, and the `expected` of the removal.
    let current = row
        .as_ref()
        .and_then(|row| row.value.clone())
        .unwrap_or_default();
    // The value the manager takes: the literal as written, or the bind choice
    // with its port as the JSON object text (no serde_json in this crate): the
    // two members, each as its own pair, the bind text escaped.
    let value = match (&a.bind, a.port) {
        (Some(bind), Some(port)) => {
            format!("{{\"bind\":\"{}\",\"port\":{port}}}", json_escape(bind))
        }
        _ => a.value.unwrap_or_default(),
    };
    // The `expected` the save sends (BL5s, brief 66 section 0 P1): a save
    // that writes a value sends the row's revision, the text the manager's
    // `setting_revision` answers; the removal (the empty value) keeps the line
    // the node holds (NS4b), and a row without a revision keeps the line too.
    let expected = if !value.is_empty() {
        row.as_ref()
            .and_then(|row| row.revision.clone())
            .unwrap_or(current.clone())
    } else {
        current.clone()
    };
    b.set_node_setting("web.listen", &value, &expected)
        .map_err(refused)?;
    match (a.bind, a.port) {
        (Some(bind), Some(port)) => {
            // The restart notice only when the choice or the port moved
            // (BL5s): the row read before the write holds the saved
            // choice, in the canonical text; a choice the manager refused
            // never reaches here.
            let moved = row
                .as_ref()
                .is_none_or(|row| match pai_core::bind::parse(&bind) {
                    Ok(choice) => {
                        pai_core::bind::canonical(&choice) != row.bind.as_deref().unwrap_or("")
                            || row.port != Some(port)
                    }
                    Err(_) => true,
                });
            if moved {
                // The choice moved the address: the restart notice, then
                // the choice's first address on this machine.
                println!("{}", strings::t("node-set-restart"));
                println!("{}", bind_url(&bind, port));
            }
        }
        _ => {
            // The value as the manager writes it: an empty one is the
            // install's address, so the comparison with the line already
            // there reads that address, not the empty text.
            let written = if value.is_empty() {
                pai_core::bff_cfg::INSTALL_LISTEN.to_string()
            } else {
                value
            };
            if written != current {
                // A written value is the address the manager judged, so it
                // parses.
                let moved = written.parse().unwrap_or(pai_core::bff_cfg::INSTALL_LISTEN);
                println!("{}", strings::t("node-set-restart"));
                println!("{}", crate::web::web_url(moved));
            }
        }
    }
    Ok(())
}

/// The text as the body of a JSON string (the quotes belong to the object
/// around it): `"` and `\` escaped, `\n`, `\r` and `\t` as their two-letter
/// escapes, the other control characters below 0x20 as `\u00XX` and the rest
/// as written.
fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u00{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The url `pai node set` prints for a bind choice (BL5): the first address
/// the choice resolves to on this machine, the loopback literal when the
/// choice resolves to nothing here; the wildcard of `all` becomes loopback, as
/// `pai web` opens it.
fn bind_url(bind: &str, port: u16) -> String {
    let ip = pai_core::bind::parse(bind)
        .ok()
        .and_then(|choice| {
            pai_core::bind::resolve(&choice, &pai_core::bind::machine_interfaces())
                .into_iter()
                .next()
        })
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
    crate::web::web_url(std::net::SocketAddr::new(ip, port))
}

/// `pai node interfaces` (BL5): the machine's interfaces as the manager lists
/// them, one line each: the name, the state and the addresses, `-` where the
/// interface holds none. The names a bind choice may hold.
fn run_node_interfaces(b: &server_control::Backend) -> Result<()> {
    for iface in b.node_interfaces().map_err(refused)? {
        let state = if iface.up {
            strings::t("node-interfaces-up")
        } else {
            strings::t("node-interfaces-down")
        };
        let addresses: Vec<String> = iface.addresses.iter().map(|a| a.ip.to_string()).collect();
        let addresses = if addresses.is_empty() {
            "-".to_string()
        } else {
            addresses.join(", ")
        };
        println!("{}  {}  {}", iface.name, state, addresses);
    }
    Ok(())
}

/// The `bench run` leg: turn the flags into a `sweep::Opts` and run it. Every
/// flag left out falls back to the Benchmark tab's own default, so a sweep and a
/// run started from the GUI measure the same thing.
fn run_bench(c: BenchCmd) -> Result<()> {
    let a = match c {
        BenchCmd::Run(a) => a,
        BenchCmd::Query(q) => return run_bench_query(*q),
        BenchCmd::Answer { campaign, text, db } => {
            let path = db.unwrap_or_else(bench::db::work_path);
            bench::query::answer(&path, &campaign, &text).map_err(|e| anyhow::anyhow!(e))?;
            println!(
                "{}",
                strings::fill("answer-recorded", &[&campaign, &path.display()])
            );
            return Ok(());
        }
        BenchCmd::Publish {
            campaigns,
            to,
            from,
        } => {
            let from = from.unwrap_or_else(bench::db::work_path);
            for (name, runs) in
                bench::query::publish(&from, &to, &campaigns).map_err(|e| anyhow::anyhow!(e))?
            {
                println!(
                    "{}",
                    strings::fill("runs-copied", &[&name, &runs, &to.display()])
                );
            }
            return Ok(());
        }
    };
    // The run's database, resolved before anything starts: a blank --db is
    // refused here, not after a run lands in settings.ini's BenchDb.
    let run_db = bench::db::run_path(a.db.as_deref(), &crate::settings::load())
        .map_err(|e| anyhow::anyhow!(e))?;
    bench::db::set_run_db(run_db);
    let values = match a.values.as_deref() {
        Some(v) => bench::sweep::parse_values(v).map_err(|e| anyhow::anyhow!(e))?,
        None => Vec::new(),
    };

    let mut plan = bench::Plan {
        mode: bench::Mode::from_str(&a.mode),
        ..bench::Plan::default()
    };
    if let Some(reps) = a.reps {
        plan.reps = reps;
    }
    // The prompt, in the one place both front ends agree on: a FILE, read here
    // rather than in the sweep so a missing or unreadable one fails before
    // anything restarts llama-server. `--prompt` is the single escape hatch and
    // the only source that is not a file (hence the `None` provenance, which is
    // what the report prints). With neither flag the configured file is used
    // (the shipped 43k prompt when none is): the same bytes the Benchmark tab runs, so a sweep from a script and a run
    // from the GUI are comparable by construction.
    let prompt_given = a.prompt.is_some() || a.prompt_file.is_some();
    if let Some(prompt) = a.prompt {
        plan.prompt = bench::normalize_prompt(&prompt);
        plan.prompt_file = None;
    } else if plan.mode == bench::Mode::Live && (a.spec.is_none() || a.prompt_file.is_some()) {
        let path = match a.prompt_file.as_deref() {
            Some(p) => p.to_path_buf(),
            None => crate::settings::load().bench_prompt_path(),
        };
        plan.prompt = bench::load_prompt_file(&path).map_err(|e| anyhow::anyhow!(e))?;
        plan.prompt_file = Some(path);
    }
    if let Some(temp) = a.temp.as_deref() {
        plan.temp = if temp.eq_ignore_ascii_case("preset") {
            None
        } else {
            Some(
                temp.parse::<f64>()
                    .with_context(|| strings::fill("temp-not-a-number", &[&temp]))?,
            )
        };
    }
    // No flag = no cap (unlike the tab, whose field always holds a number):
    // how long the model talks under a setting is part of what a sweep shows.
    plan.max_tokens = a.max_tokens.unwrap_or(0);
    if let Some(v) = a.image_size.as_deref() {
        plan.image_size =
            bench::parse_image_size(v).map_err(|e| anyhow::anyhow!("--image-size: {e}"))?;
    }
    if let Some(img) = a.image.as_deref() {
        // Refused now, not after the first restart: an unreadable image.
        std::fs::read(img)
            .map_err(|e| anyhow::anyhow!("--image {}: {e}", img.display()))
            .and_then(|b| {
                image::guess_format(&b)
                    .map_err(|e| anyhow::anyhow!("--image {}: {e}", img.display()))
            })?;
        plan.image = Some(img.to_path_buf());
    }
    let concurrency_all = a.concurrency.as_deref() == Some("all");
    if let Some(c) = a.concurrency.as_deref().filter(|c| *c != "all") {
        plan.concurrency = bench::Concurrency::from_str(c)
            .ok_or_else(|| anyhow::anyhow!(strings::fill("concurrency-unknown", &[&c])))?;
    }
    // Refused by value rather than parsed leniently: an entry the parser drops
    // is a length or a depth the sweep silently never measures.
    if let Some(lens) = a.prompt_lens.as_deref() {
        if let Some(problem) = bench::int_list_problem("--prompt-lens", lens) {
            anyhow::bail!(problem);
        }
        plan.prompt_lens = bench::parse_int_list(lens);
    }
    if let Some(depths) = a.depths.as_deref() {
        if let Some(problem) = bench::int_list_problem("--depths", depths) {
            anyhow::bail!(problem);
        }
        plan.depths = bench::parse_int_list(depths);
    }
    if let Some(n_gen) = a.n_gen {
        plan.n_gen = n_gen;
    }

    // Beside --spec, every method flag given replaces the spec's value.
    let derive = bench::spec::Derive {
        prompt: prompt_given.then(|| vec![(plan.prompt_file.clone(), plan.prompt.clone())]),
        temp: a.temp.is_some().then_some(plan.temp),
        max_tokens: a.max_tokens,
        image_size: a.image_size.is_some().then_some(plan.image_size),
        image: a.image.is_some().then(|| plan.image.clone()),
        reps: a.reps,
        concurrency: a
            .concurrency
            .as_deref()
            .map(|_| (!concurrency_all).then_some(plan.concurrency)),
    };
    let opts = bench::sweep::Opts {
        model_profile: a.model_profile,
        key: a.key,
        values,
        plan,
        apply: bench::sweep::Apply::from_str(&a.apply),
        restore_to: a.restore_to,
        campaign: a.campaign.unwrap_or_default(),
        question: a.question.unwrap_or_default(),
    };
    // Loaded before the lock, so a broken spec fails at once instead of after
    // a wait for the cards.
    let spec = match a.spec.as_deref() {
        Some(s) => Some(bench::spec::load(s).map_err(|e| anyhow::anyhow!(e))?),
        None => None,
    };
    bench::interrupt::install().map_err(|e| anyhow::anyhow!(e))?;
    // For the whole sweep, every pass and scenario included: another
    // benchmark on the same cards would be measured as this one's.
    let _gpu = bench::gpu_lock::acquire(|m| println!("{m}")).map_err(|e| anyhow::anyhow!(e))?;
    if let Some(spec) = &spec {
        bench::spec::run(spec, &opts, &derive, &a.only).map_err(|e| anyhow::anyhow!(e))?;
        return Ok(());
    }
    if !concurrency_all {
        bench::sweep::run(&opts).map_err(|e| anyhow::anyhow!(e))?;
        return Ok(());
    }
    // One campaign for every scenario: name it now, or each sweep would
    // stamp its own.
    let campaign = if opts.campaign.is_empty() {
        format!("sweep-{}", bench::stamp(bench::now_secs()))
    } else {
        opts.campaign.clone()
    };
    let mut problems = Vec::new();
    for c in bench::sweep::all_scenarios(&opts.model_profile).map_err(|e| anyhow::anyhow!(e))? {
        let o = bench::sweep::Opts {
            plan: bench::Plan {
                concurrency: c,
                ..opts.plan.clone()
            },
            campaign: campaign.clone(),
            ..opts.clone()
        };
        if let Err(e) = bench::sweep::run(&o) {
            problems.push(strings::fill("concurrency-failed", &[&c.as_str(), &e]));
        }
    }
    if !problems.is_empty() {
        anyhow::bail!(problems.join("; "));
    }
    Ok(())
}

fn run_bench_query(q: BenchQuery) -> Result<()> {
    use bench::query::{Cmd, Filters, Format, Opts};
    let path = q.db.unwrap_or_else(bench::db::work_path);
    let conn = bench::db::open_ro(&path).map_err(|e| anyhow::anyhow!(e))?;
    let cmd = match q.what {
        QueryWhat::Campaigns => Cmd::Campaigns,
        QueryWhat::Models => Cmd::Models,
        QueryWhat::Machines => Cmd::Machines,
        QueryWhat::Prompts => Cmd::Prompts,
        QueryWhat::Runs => Cmd::Runs,
        QueryWhat::Summary => Cmd::Summary,
        QueryWhat::Results => Cmd::Results,
        QueryWhat::Run { id } => Cmd::Run(id),
        QueryWhat::Diff { a, b } => Cmd::Diff(a, b),
        QueryWhat::Sql { query } => Cmd::Sql(query),
    };
    let filters = Filters {
        run_id: None,
        campaign: q.campaign,
        model: q.model,
        gpu: q.gpu,
        device: q.device,
        llama: q.llama,
        status: q.status,
        since: q.since,
        params: q.param,
        prompt: q.prompt,
    };
    let opts = Opts {
        format: Format::from_str(&q.format),
        full: q.full,
        show: q.show,
    };
    let table = bench::query::run(&conn, &cmd, &filters, &opts).map_err(|e| anyhow::anyhow!(e))?;
    println!("{}", bench::query::render(&table, &opts));
    Ok(())
}

/// The aligned body of `server show`, one `  Label        value` row per field
/// (the label column fits the longest key, "RocblasUseHipblaslt:"). Pure so the
/// test below can pin that every `ServerConfig` field is printed; a field added
/// to the schema but forgotten here would otherwise be a silent omission.
///
/// For the backend `kind` on `os` (pure): an unset ModelsDir or
/// StateDir prints the folder the instance really uses with "(default)":
/// under the manager on Linux and Windows the instance's defaults
/// `default_models` and `instance_state` (`paths::default_models_dir`,
/// `paths::instance_state_dir` with the instance's id joined), not the
/// user's own. A key the manager withheld (`api_key_withheld`) prints as
/// "(set, withheld)".
fn show_lines_for(
    cfg: &server_cfg::ServerConfig,
    kind: server_control::Kind,
    os: server_control::Os,
    default_models: &std::path::Path,
    instance_state: &std::path::Path,
    api_key_withheld: bool,
) -> String {
    let mut out = String::new();
    let mut row = |label: &str, value: String| {
        out.push_str(&format!("  {label:<21} {value}\n"));
    };
    // The address is the instance's record since IP7e: under the manager these
    // two keys of the profile print nothing, the record's address does (the
    // `Show` leg shows it). `Direct` keeps the profile's own two rows.
    if !server_control::address_in_record(kind) {
        row("Port:", cfg.port.map_or("-".into(), |v| v.to_string()));
        row(
            "Hostname:",
            cfg.hostname.clone().unwrap_or_else(|| "-".into()),
        );
    }
    row(
        "Threads:",
        cfg.threads.map_or_else(|| "auto".into(), |v| v.to_string()),
    );
    row(
        "ThreadsBatch:",
        cfg.threads_batch
            .map_or_else(|| "auto".into(), |v| v.to_string()),
    );
    row(
        "ModelsMax:",
        cfg.models_max
            .map_or_else(|| "auto (default: 4)".into(), |v| v.to_string()),
    );
    row(
        "ModelsMemoryMargin:",
        cfg.models_memory_margin
            .map_or_else(|| "off (default)".into(), |v| format!("{v} MiB")),
    );
    let configured = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.trim().is_empty());
    row(
        "ModelsDir:",
        if server_control::dirs_left_unset(kind, os) && !configured(&cfg.models_dir) {
            format!("{} (default)", default_models.display())
        } else {
            cfg.models_dir.clone().unwrap_or_else(|| "-".into())
        },
    );
    row(
        "RocblasUseHipblaslt:",
        cfg.rocblas_use_hipblaslt.map_or_else(
            || "default (rocBLAS decides)".into(),
            |v| {
                if v {
                    "on (hipBLASLt)".into()
                } else {
                    "off (Tensile)".to_string()
                }
            },
        ),
    );
    row(
        "RocmHostMemoryGtt:",
        cfg.rocm_host_memory_gtt.map_or_else(
            || "on (default, GTT)".into(),
            |v| {
                if v {
                    "on (GTT)".into()
                } else {
                    "off (the runtime's defaults)".to_string()
                }
            },
        ),
    );
    row(
        "MoeCacheDirectIo:",
        cfg.moe_cache_direct_io.map_or_else(
            || "default (llama.cpp decides)".into(),
            |v| if v { "on".into() } else { "off".to_string() },
        ),
    );
    row(
        "CudaAllreduce:",
        cfg.cuda_allreduce
            .clone()
            .unwrap_or_else(|| "default (the backend decides)".into()),
    );
    row(
        "NcclSocketIfname:",
        cfg.nccl_socket_ifname
            .clone()
            .unwrap_or_else(|| "lo (default)".into()),
    );
    row("CudaDisableGraphs:", cfg.cuda_disable_graphs.to_string());
    row("AttnRotDisable:", cfg.attn_rot_disable.to_string());
    row("RocprofAttach:", cfg.rocprof_attach.to_string());
    row(
        "Webui:",
        cfg.webui
            .map_or_else(|| "true (default)".into(), |v| v.to_string()),
    );
    row(
        "WebuiMcpProxy:",
        cfg.webui_mcp_proxy
            .map_or_else(|| "false (default)".into(), |v| v.to_string()),
    );
    row(
        "LogVerbosity:",
        cfg.log_verbosity
            .map_or_else(|| "4 (default)".into(), |v| v.to_string()),
    );
    row(
        "SaveStateOnShutdown:",
        cfg.save_state_on_shutdown
            .map_or_else(|| "false (default)".into(), |v| v.to_string()),
    );
    row(
        "StateDir:",
        if configured(&cfg.state_dir) {
            cfg.state_dir.clone().unwrap_or_default()
        } else {
            let dir = server_cfg::effective_state_dir(cfg, kind, os, instance_state);
            format!("{} (default)", dir.display())
        },
    );
    row(
        "OpencodeBaseUrl:",
        cfg.opencode_base_url
            .clone()
            .unwrap_or_else(|| "auto (host:port, /v1 appended)".into()),
    );
    row(
        "OpencodeApiKey:",
        cfg.opencode_api_key.clone().unwrap_or_else(|| {
            if api_key_withheld {
                "(set, withheld)".into()
            } else {
                "(none)".into()
            }
        }),
    );
    // The profile's tags: metadata for the web UI, never a llama-server flag.
    // The value is the file's own spelling, the `a,b` of `Tags = a,b`, so what
    // is read back is what the profile carries.
    row(
        "Tags:",
        if cfg.tags.is_empty() {
            "-".into()
        } else {
            cfg.tags.join(",")
        },
    );
    out
}

/// Where a configuration file is, to show the user: the seam's answer.
fn config_path(file: ConfigFile) -> std::path::PathBuf {
    server_control::backend().config_path(file)
}

/// The name of the server profile the instance runs, from the names the manager
/// answers; `None` when they cannot be read, or the profile has no name (V4b).
fn server_profile_name(b: &server_control::Backend) -> Option<String> {
    let id = b
        .instances()
        .ok()?
        .into_iter()
        .find(|i| i.id == b.instance_id())?
        .server_profile?;
    profile_names(b)
        .ok()?
        .into_iter()
        .find(|p| p.kind == "server" && p.id == id)
        .map(|p| p.name)
        .filter(|name| !name.is_empty())
}

fn run_server(c: ServerCmd) -> Result<()> {
    match c {
        ServerCmd::Show => {
            let cfg = server_cfg::load().map_err(anyhow::Error::msg)?;
            println!("server.ini: {}", config_path(ConfigFile::Server).display());
            let b = server_control::backend();
            if let Some(name) = server_profile_name(b) {
                println!("  {:<21} {}", strings::t("show-label-server-profile"), name);
            }
            // The address is the instance's record under the manager (IP7e):
            // its row rides above the profile's, which carries neither key.
            if server_control::address_in_record(b.kind()) {
                let addr = b
                    .instances()
                    .ok()
                    .and_then(|rows| {
                        rows.into_iter()
                            .find(|i| i.id == b.instance_id())
                            .map(|i| address_text(i.hostname.as_deref(), i.port))
                    })
                    .unwrap_or_else(|| "-".into());
                println!("  {:<21} {}", strings::t("show-label-address"), addr);
            }
            // The StateDir shown as the default is the folder of the instance
            // this command drives: the engine's state root joined with its id,
            // as the launch passes it.
            let instance_state = crate::paths::instance_state_dir().join(b.instance_id());
            // Under the manager the ModelsDir row is the node's folder, the
            // `ModelsDir()` answer (F3b): a failed call prints its refusal in
            // the row, a blank answer shows the default folder (F5: the
            // profile's own key is not used there). Direct never asks.
            let mut shown = cfg.clone();
            if let server_control::Backend::Manager(m) = b {
                match m.models_dir() {
                    Ok(d) if !d.trim().is_empty() => shown.models_dir = Some(d),
                    Ok(_) => shown.models_dir = None,
                    Err(e) => shown.models_dir = Some(e.text()),
                }
            }
            print!(
                "{}",
                show_lines_for(
                    &shown,
                    b.kind(),
                    server_control::Os::current(),
                    &crate::paths::default_models_dir(),
                    &instance_state,
                    b.api_key_withheld(),
                )
            );
            Ok(())
        }
        ServerCmd::Set(s) => {
            // The address of an instance is its record's, not a key of the
            // server profile (IP7e): the two flags are retired under the
            // manager, said before anything is read or written. macOS keeps
            // the per-user file, where they stay keys of the profile.
            if server_control::address_in_record(server_control::backend().kind())
                && (s.port.is_some() || s.hostname.is_some())
            {
                bail!("{}", strings::t("server-set-address-retired"));
            }
            // Under the manager the node's folder is `[Node] ModelsDir` of
            // manager.ini (F3b), not a key of the server profile: refused before
            // the profile is read or written, a blank value too.
            if server_control::backend().kind() == server_control::Kind::Manager
                && s.models_dir.is_some()
            {
                bail!(
                    "{}",
                    strings::fill(
                        "server-set-models-dir-retired",
                        &[&crate::paths::manager_ini().display()]
                    )
                );
            }
            let mut cfg = server_cfg::load().map_err(anyhow::Error::msg)?;
            s.apply(&mut cfg);
            server_cfg::save(&cfg).with_context(|| strings::t("save-server-settings-failed"))?;
            println!(
                "{}",
                strings::fill("wrote-file", &[&config_path(ConfigFile::Server).display()])
            );
            Ok(())
        }
        ServerCmd::Boot { state } => {
            println!(
                "{}",
                run_server_boot_with(state, server_control::backend())?
            );
            Ok(())
        }
    }
}

/// `server boot [on|off]` on `server`: the line to print, the start at boot
/// as it stands once set.
fn run_server_boot_with(
    state: Option<OnOff>,
    server: &crate::server_control::Backend,
) -> Result<String> {
    let on = match state {
        None => server.boot_enabled().map_err(anyhow::Error::msg)?,
        Some(state) => {
            let on = state == OnOff::On;
            server.set_boot_enabled(on).map_err(anyhow::Error::msg)?;
            on
        }
    };
    Ok(if on {
        strings::t("server-boot-on")
    } else {
        strings::t("server-boot-off")
    })
}

/// The model profile `given` names: an id it is first, else the name it shows as
/// (V4b), both ignoring case like the whole INI section layer (read_section,
/// rename_section, delete_section all use eq_ignore_ascii_case). The writers
/// below act on the STORED id so the header is hit whatever case the user typed.
fn find_listed(given: &str) -> Result<model_profiles::Listed> {
    let mut listed = model_profiles::load_listed();
    let at = model_profiles::position_named(&listed, given, |l| &l.model_profile);
    at.map(|i| listed.remove(i))
        .ok_or_else(|| anyhow::anyhow!(strings::fill("model-profile-not-listed", &[&given])))
}

/// The ids and the names the model profiles hold: a new id or name must clash
/// with neither (V4b).
fn taken_ids_and_names() -> Vec<String> {
    model_profiles::load_listed()
        .into_iter()
        .flat_map(|l| [l.model_profile.id, l.model_profile.name])
        .collect()
}

fn run_model_profile(c: ModelProfileCmd) -> Result<()> {
    match c {
        ModelProfileCmd::List => {
            let listed = model_profiles::load_listed();
            // Under the manager a model profile has no switch state (IP7f):
            // the pool is one file, so no row carries the switched-off mark and
            // no line names the switched-off file.
            let switched = server_control::profile_has_switch(server_control::backend().kind());
            println!("models.ini: {}", config_path(ConfigFile::Models).display());
            if switched && listed.iter().any(|l| !l.enabled) {
                println!(
                    "{}",
                    strings::fill(
                        "switched-off-file",
                        &[&config_path(ConfigFile::ModelsDisabled).display()]
                    )
                );
            }
            if listed.is_empty() {
                println!("{}", strings::t("no-model-profiles-defined"));
            }
            for l in listed {
                let off = if !switched || l.enabled {
                    String::new()
                } else {
                    strings::t("model-profile-off-mark")
                };
                println!(
                    "  [{}]{off}  model={}",
                    l.model_profile.name, l.model_profile.model
                );
            }
            Ok(())
        }
        ModelProfileCmd::Show { id } => {
            let l = find_listed(&id)?;
            if !l.enabled {
                println!("{}", strings::t("model-profile-parked"));
            }
            // Shown under its name: the header is the name, and the name key is
            // not written (V4b).
            let mut shown = l.model_profile.clone();
            shown.id = shown.name.clone();
            let mut section = model_profiles::render_section(&shown);
            if server_control::backend()
                .record()
                .map_err(refused)?
                .is_some()
            {
                section = server_control::neutral_spelling(&section);
            }
            println!("{section}");
            Ok(())
        }
        ModelProfileCmd::Delete {
            id,
            delete_files,
            even_if_shared,
        } => run_model_profile_delete(&id, &delete_files, even_if_shared),
        ModelProfileCmd::Enable { id } => set_model_profile_enabled(&id, true),
        ModelProfileCmd::Disable { id } => set_model_profile_enabled(&id, false),
        ModelProfileCmd::Download(a) => run_model_profile_download(*a),
        ModelProfileCmd::Fit { path } => run_model_profile_fit(&path),
    }
}

/// The server profile a model-profile delete or download takes its folder from
/// (IP7a, PLAN 36a). Under the manager it is read through the backend: a
/// `NoInstance` (no instance named `default`, so no profile to read) gives the
/// defaults, and the node's folder answers `models_dir_from`; any other refusal
/// ends the command with the manager's words. Direct reads the per-user file.
fn model_profile_folder_cfg() -> Result<server_cfg::ServerConfig> {
    match server_control::backend() {
        server_control::Backend::Manager(m) => {
            match m.read_config(server_control::ConfigFile::Server) {
                Ok(text) => Ok(server_cfg::from_text(text.as_deref().unwrap_or(""))),
                Err(pai_core::client::ClientError::NoInstance) => {
                    Ok(server_cfg::ServerConfig::default())
                }
                Err(e) => Err(refused(e)),
            }
        }
        server_control::Backend::Direct => server_cfg::load().map_err(anyhow::Error::msg),
    }
}

/// `model-profile delete`: the section, then the linked files `which` names (none by
/// default). Everything that can refuse is checked BEFORE the section goes: an
/// unknown id, and a picked file another model profile references (`shared_refusal`,
/// lifted by `even_if_shared`). A file that then fails to delete does not undo
/// the rest; it is reported and the command exits with an error.
fn run_model_profile_delete(id: &str, which: &[FileKind], even_if_shared: bool) -> Result<()> {
    use crate::linked_files;
    // ini::delete_section is a documented no-op for a missing section,
    // so look the id up first (mirroring Show), or a typo'd id gets a
    // "Removed" message for a model profile that never existed.
    let listed = model_profiles::load_listed();
    let l = find_listed(id)?;
    let real_id = l.model_profile.id.clone();
    let name = l.model_profile.name.clone();
    // Under the manager the files are the ones the manager lists: the user who
    // runs the command may not see into the models folder.
    let linked = if server_control::backend().kind() == server_control::Kind::Direct {
        let all: Vec<model_profiles::ModelProfile> =
            listed.into_iter().map(|l| l.model_profile).collect();
        linked_files::linked_files(&l.model_profile, &all)
    } else {
        let rows = server_control::backend()
            .linked_files(&real_id)
            .map_err(refused)?;
        rows.into_iter().map(|r| r.file).collect()
    };
    let chosen = pick_files(&linked, which);
    for kind in which.iter().filter(|k| **k != FileKind::All) {
        if !linked.iter().any(|f| kind.covers(f.role)) {
            let word = clap::ValueEnum::to_possible_value(kind)
                .map(|v| v.get_name().to_string())
                .unwrap_or_default();
            eprintln!("{}", strings::fill("no-file-of-kind", &[&word, &name]));
        }
    }
    // Under the manager the manager judges sharing (its files verb refuses), so
    // only the Direct branch checks the shared files here (PLAN 26).
    if !even_if_shared && server_control::backend().kind() == server_control::Kind::Direct {
        if let Some(refusal) = shared_refusal(&chosen) {
            anyhow::bail!(refusal);
        }
    }
    // The picked files sit under the ModelsDir of the server profile the
    // instance's record names, so that profile is read before the section
    // goes: a refused read ends the command with the manager's own words,
    // leaving the section in `models.ini` and the files on disk (IP7a). On
    // Direct the folder follows that profile; under the manager the folder is
    // the manager's ModelsDir (or the node's default) and the read only serves
    // the refusal gate. A manager with no instance named `default` has no
    // profile to read, and `NoInstance` is no refusal here (PLAN 36a). No file
    // picked: no folder to resolve.
    let models_dir = if chosen.is_empty() {
        None
    } else {
        let cfg = model_profile_folder_cfg()?;
        Some(
            server_cfg::models_dir_from(
                &cfg,
                server_control::backend(),
                server_control::Os::current(),
                &crate::paths::default_models_dir(),
            )
            .map_err(|e| anyhow::anyhow!(e.text()))?,
        )
    };
    let b = server_control::backend();
    // Under the manager the picked files are the manager's to delete: its files
    // verb removes the section and those files together, and answers what it did
    // (PLAN 26). The client deletes nothing itself there.
    let mut manager_files = None;
    if b.kind() == server_control::Kind::Direct {
        model_profiles::delete(&real_id)
            .with_context(|| strings::t("delete-model-profile-failed"))?;
    } else if chosen.is_empty() {
        let a = b.delete_model_profile(&real_id).map_err(refused)?;
        print_affected(b, &a);
    } else {
        let mut roles: Vec<linked_files::Role> = Vec::new();
        for f in &chosen {
            if !roles.contains(&f.role) {
                roles.push(f.role);
            }
        }
        manager_files = Some(
            b.delete_model_profile_with_files(&real_id, &roles, even_if_shared)
                .map_err(refused)?,
        );
    }
    let file = if l.enabled {
        config_path(ConfigFile::Models)
    } else {
        config_path(ConfigFile::ModelsDisabled)
    };
    println!(
        "{}",
        strings::fill("removed-model-profile-from", &[&name, &file.display()])
    );
    let mut failed = 0;
    if chosen.is_empty() {
        if !linked.is_empty() {
            let names: Vec<String> = linked.iter().map(|f| f.name()).collect();
            println!("{}", strings::fill("kept-files", &[&names.join(", ")]));
        }
    } else {
        let out = match manager_files {
            Some(deleted) => {
                for p in &deleted.outside {
                    println!("{}", strings::fill("file-outside-kept", &[&p]));
                }
                for p in &deleted.kept {
                    println!("{}", strings::fill("strata-file-kept", &[&p]));
                }
                deleted.outcome
            }
            None => linked_files::delete(
                &chosen,
                models_dir.as_deref().unwrap_or_default(),
                even_if_shared,
            ),
        };
        for (f, size) in &out.removed {
            println!(
                "{}",
                strings::fill(
                    "deleted-file",
                    &[&f.display(), &crate::hf::format_size(*size)]
                )
            );
        }
        for d in &out.dirs_removed {
            println!("{}", strings::fill("removed-empty-folder", &[&d.display()]));
        }
        for (f, e) in &out.failed {
            eprintln!("{}", strings::fill("file-not-deleted", &[&f.display(), &e]));
        }
        failed = out.failed.len();
    }
    if failed > 0 {
        anyhow::bail!(strings::fill("model-profile-gone-files-not", &[&failed]));
    }
    Ok(())
}

/// A `--id` for `model-profile download`, checked before anything is fetched: a
/// valid section name (`model_profiles::valid_id`) that no model profile holds in ANY case
/// (`model_profiles::id_taken`; headers match case-insensitively, so a namesake
/// would be replaced wholesale).
fn check_download_id(id: &str, existing: &[String]) -> Result<()> {
    if id.is_empty() || !model_profiles::valid_id(id) {
        anyhow::bail!(strings::fill("id-flag-invalid", &[&id]));
    }
    if model_profiles::id_taken(id, existing) {
        anyhow::bail!(strings::fill("id-flag-taken", &[&id]));
    }
    Ok(())
}

/// How often the manager's download row is read while its job runs.
const DOWNLOAD_POLL: std::time::Duration = std::time::Duration::from_millis(500);

/// DL1: the download under the manager. The manager's job fetches the
/// candidate the spec resolved (its first file, the sidecars the flags name)
/// and creates a model profile named as the local download would name it
/// (`model_profiles::new_model_profile_id`, unused against `existing`); this
/// follows the job's row until it ends, then adds the new profile to the
/// `--instance-profile` entry and saves the fit's placement into it (without
/// the flag the placement is printed as advice). Answers `false` when the manager has no
/// download verb on this OS (a Windows manager answers `not-on-this-os`), so
/// the local path runs.
fn run_manager_download(
    listing: &crate::hf::Listing,
    a: &ModelProfileDownload,
    sidecar: Option<crate::hf::Sidecar>,
    models_dir: &std::path::Path,
    existing: &[String],
) -> Result<bool> {
    let candidate = &listing.candidates[listing.default];
    let file = candidate.primary();
    if let Some(kind) = sidecar {
        if candidate.sidecar(kind).is_none() {
            bail!(
                "{}",
                crate::hf::HfError::SidecarMissing { what: kind.label() }
            );
        }
    }
    let mut sidecars = Vec::new();
    if !a.no_mmproj && candidate.mmproj.is_some() {
        sidecars.push("mmproj".to_string());
    }
    if let Some(kind) = sidecar {
        sidecars.push(kind.label().to_ascii_lowercase());
    }
    let name = model_profiles::new_model_profile_id(&file.path, existing);
    let job =
        match server_control::backend().start_download(&listing.repo, &file.path, &sidecars, &name)
        {
            Ok(job) => job,
            Err(pai_core::client::ClientError::Invalid(r)) if r.key == "not-on-this-os" => {
                return Ok(false)
            }
            Err(e) => return Err(refused(e)),
        };
    println!("{}", strings::t("download-job-detached"));
    let row = follow_download(&job)?;
    println!(
        "{}",
        strings::fill("download-job-done", &[&models_dir.display()])
    );
    if let Some(profile) = row.profile {
        println!("{}", strings::fill("download-job-created", &[&profile]));
        if let Some(entry) = a.instance_profile.as_deref() {
            match server_control::backend().add_instance_profile_model(entry, &profile) {
                Ok((shadow, _)) => {
                    println!(
                        "{}",
                        strings::fill("download-job-entry-added", &[&entry, &profile])
                    );
                    save_created_placement(entry, &shadow, &profile, sidecar);
                }
                Err(e) => println!(
                    "{}",
                    strings::fill("download-entry-refused", &[&entry, &profile, &e.text()])
                ),
            }
        } else if let Some(line) =
            placement_line(&created_fit(&profile, sidecar, machine_budget().as_ref()))
        {
            println!("{line}");
            println!("{}", strings::t("placement-advice"));
        }
    } else if let Some(entry) = a.instance_profile.as_deref() {
        println!("{}", strings::fill("download-job-no-entry", &[&entry]));
    }
    Ok(true)
}

/// The fit of the model profile `id` the manager's job created, from the files
/// its pool section names (`draft` is the kind `--draft` asked for). A file the
/// fit cannot read leaves the placement out, as in the local download.
fn created_fit(
    id: &str,
    draft: Option<crate::hf::Sidecar>,
    budget: Option<&crate::hf_fit::Budget>,
) -> model_profiles::ModelProfile {
    let section = model_profiles::load_all()
        .into_iter()
        .find(|p| p.id == id)
        .unwrap_or_default();
    let path = |v: &str| (!v.is_empty()).then(|| std::path::PathBuf::from(v));
    let d = crate::hf::Downloaded {
        repo: String::new(),
        project_url: String::new(),
        model: section.model.clone().into(),
        mmproj: path(&section.mmproj),
        draft: draft.zip(path(&section.model_draft)),
    };
    crate::hf::model_profile_from_download(&d, &[], budget)
}

/// Save the fit's placement of the model profile `id` into the new entry
/// `[<entry>/<shadow>]` and say what happened. The model is downloaded, so a
/// refused save is only reported.
fn save_created_placement(entry: &str, shadow: &str, id: &str, draft: Option<crate::hf::Sidecar>) {
    let Some(budget) = machine_budget() else {
        println!(
            "{}",
            strings::fill(
                "placement-estimate-unavailable",
                &[&crate::hf_fit::no_gpu()]
            )
        );
        return;
    };
    let fit = created_fit(id, draft, Some(&budget));
    let Some((keys, note)) = placement_parts(&fit) else {
        println!("{}", strings::fill("placement-estimate-failed", &[&id]));
        return;
    };
    let files = server_control::backend();
    let saved = crate::hf::split_placement(files, &fit).and_then(|(_, placement)| {
        crate::hf::save_entry_placement(files, entry, shadow, &placement)
    });
    match saved {
        Ok(()) => println!(
            "{}",
            strings::fill("placement-in-entry", &[&entry, &keys, &note])
        ),
        Err(e) => println!(
            "{}",
            strings::fill("download-placement-refused", &[&entry, &e.text()])
        ),
    }
}

/// Follows the download job `job` until its row ends, one read per interval,
/// the progress on stderr. A failed or cancelled job ends the command with
/// its error; the row of a done job is returned. There is no bound on the
/// total wait: a large download takes hours, so the loop runs until the row
/// ends (a manager restart ends it with `download-unknown`).
fn follow_download(job: &str) -> Result<pai_core::client::DownloadJob> {
    use pai_core::client::DownloadState;
    loop {
        let rows = server_control::backend().downloads().map_err(refused)?;
        let Some(row) = rows.into_iter().find(|r| r.job == job) else {
            bail!(strings::fill("download-unknown", &[&job]));
        };
        match row.state {
            DownloadState::Running => {
                eprint!(
                    "{}",
                    strings::fill(
                        "download-job-progress",
                        &[
                            &crate::hf::format_size(row.done),
                            &crate::hf::format_size(row.total)
                        ],
                    )
                );
                std::thread::sleep(DOWNLOAD_POLL);
            }
            DownloadState::Done => {
                eprintln!();
                return Ok(row);
            }
            DownloadState::Failed => {
                eprintln!();
                bail!(strings::fill(
                    "download-failed",
                    &[&row.error.unwrap_or_default()]
                ));
            }
            DownloadState::Cancelled => {
                eprintln!();
                bail!(strings::t("download-cancelled"));
            }
        }
    }
}

/// `model-profile download`: words are a search (`search_report`, then exit);
/// a repository is listed, picked, downloaded (progress on stderr, one line
/// rewritten in place), derive the model profile, save it. Ctrl+C ends this process;
/// the child, which has no console of its own (`CREATE_NO_WINDOW`), then reads
/// EOF on its stdin pipe and exits, leaving its partial in the staging tree,
/// so the next run of the same download resumes it. Under the manager the
/// manager's job downloads and creates the profile (`run_manager_download`):
/// Ctrl+C then stops only this command, the download goes on in the manager,
/// and `--instance-profile` is not applied.
fn run_model_profile_download(a: ModelProfileDownload) -> Result<()> {
    use crate::hf;
    let token = hf::token_from_env();
    // The instance's server profile, read through the instance's record, is
    // checked before anything is fetched: reading it needs `control`, which
    // polkit grants without a password only in the active session, so a shell
    // outside one is refused and the refusal ends the command with the
    // manager's own words, fetching nothing (IP7a). On Direct the files land in
    // the folder that profile names; under the manager the folder is the
    // manager's ModelsDir (or the node's default) and the read only serves the
    // refusal gate.
    let cfg = model_profile_folder_cfg()?;
    let models_dir = std::path::PathBuf::from(
        server_cfg::models_dir_from(
            &cfg,
            server_control::backend(),
            server_control::Os::current(),
            &crate::paths::default_models_dir(),
        )
        .map_err(|e| anyhow::anyhow!(e.text()))?,
    );
    // The dialog's rule (`hf::classify_input`): a spec lists, words search.
    let input = if a.search {
        hf::Input::Query(hf::parse_query(&a.spec)?)
    } else {
        hf::classify_input(&a.spec)?.ok_or_else(|| anyhow::anyhow!(strings::t("enter-a-search")))?
    };
    let mut spec = match input {
        hf::Input::Spec(spec) => spec,
        hf::Input::Query(query) => {
            let hits = hf::search(&query, a.limit, token.as_ref())?;
            for line in search_report(&query, &hits) {
                println!("{line}");
            }
            return Ok(());
        }
    };
    let existing = taken_ids_and_names();
    if let Some(id) = &a.id {
        check_download_id(id, &existing)?;
        // The manager's job names the profile from its file (DL1): a Windows
        // manager has no such verb and keeps the local path, where --id holds.
        if server_control::backend().kind() == server_control::Kind::Manager && !cfg!(windows) {
            bail!(strings::t("download-id-under-manager"));
        }
    }
    // `--quant` overrides the spec's own tag or file.
    if let Some(q) = &a.quant {
        if q.ends_with(".gguf") {
            spec.file = Some(q.clone());
        } else {
            spec.tag = Some(q.clone());
            spec.file = None;
        }
    }
    let listing = hf::list_repo(&spec, token.as_ref())?;
    let sidecar = match a.draft.as_deref() {
        Some(d) => Some(
            hf::Sidecar::parse(d)
                .ok_or_else(|| anyhow::anyhow!(strings::fill("draft-flag-invalid", &[&d])))?,
        ),
        None => None,
    };
    if a.list {
        // The placement estimate per quantization (`hf_fit`): every header
        // read in parallel, against this machine's GPUs and RAM.
        let fit = crate::hf_fit::budget(&crate::devices::list(), crate::hf_fit::system_ram_total());
        let shapes = match &fit {
            Some(_) => {
                eprintln!(
                    "{}",
                    strings::fill("reading-gguf-headers", &[&listing.candidates.len()])
                );
                let got: std::sync::Mutex<Vec<crate::hf_fit::ShapeResult>> =
                    std::sync::Mutex::new(vec![
                        Err(strings::t("shape-not-read"));
                        listing.candidates.len()
                    ]);
                crate::hf_fit::fetch_shapes(
                    &hf::Curl,
                    &hf::endpoint(),
                    &listing.repo,
                    &listing.commit,
                    &listing.candidates,
                    token.as_ref(),
                    &|| true,
                    &|i, r| got.lock().unwrap()[i] = r.map_err(|e| e.to_string()),
                );
                got.into_inner().unwrap()
            }
            None => Vec::new(),
        };
        // The extras each row counts: its mmproj unless --no-mmproj, the
        // --draft drafter where the row has one (its header read once per
        // file; unreadable, its size alone).
        let mut drafts: std::collections::HashMap<
            String,
            Result<std::sync::Arc<crate::hf_fit::DraftShape>, String>,
        > = std::collections::HashMap::new();
        if let (Some(_), Some(kind)) = (&fit, sidecar) {
            for f in listing.candidates.iter().filter_map(|c| c.sidecar(kind)) {
                if !drafts.contains_key(&f.path) {
                    let r = crate::hf_fit::fetch_draft_shape(
                        &hf::Curl,
                        &hf::endpoint(),
                        &listing.repo,
                        &listing.commit,
                        f,
                        token.as_ref(),
                    );
                    drafts.insert(f.path.clone(), r.map_err(|e| e.to_string()));
                }
            }
        }
        let extras: Vec<crate::hf_fit::Extras> = listing
            .candidates
            .iter()
            .map(|c| {
                crate::hf_fit::extras_of(c, !a.no_mmproj, sidecar, &|f| {
                    drafts.get(&f.path).cloned()
                })
                .unwrap_or_default()
            })
            .collect();
        for line in list_report(
            &listing,
            fit.as_ref()
                .map(|b| (b, shapes.as_slice(), extras.as_slice())),
        ) {
            println!("{line}");
        }
        if fit.is_none() {
            println!(
                "{}",
                strings::fill(
                    "placement-estimate-unavailable",
                    &[&crate::hf_fit::no_gpu()]
                )
            );
        }
        return Ok(());
    }
    for line in list_report(&listing, None) {
        println!("{line}");
    }
    if server_control::backend().kind() == server_control::Kind::Manager
        && run_manager_download(&listing, &a, sidecar, &models_dir, &existing)?
    {
        return Ok(());
    }

    let job = hf::DownloadJob::new(
        &listing,
        listing.default,
        !a.no_mmproj,
        sidecar,
        models_dir.clone(),
        token,
    )?;
    println!(
        "{}",
        strings::fill(
            "downloading-into",
            &[&job.candidate.primary().path, &models_dir.display()]
        )
    );

    let (tx, rx) = std::sync::mpsc::channel();
    let _handle = hf::spawn_download(
        job,
        |p| {
            eprint!(
                "{}",
                strings::fill(
                    "download-progress",
                    &[
                        &hf::format_size(p.done),
                        &hf::format_size(p.total),
                        &p.files_done,
                        &p.files_total,
                        &format!("{:<60}", p.file),
                    ],
                )
            );
        },
        move |r| {
            let _ = tx.send(r);
        },
    );
    let done = rx
        .recv()
        .with_context(|| strings::t("download-thread-ended"))?;
    eprintln!();
    let d = done?;
    println!(
        "{}",
        strings::fill("downloaded-model", &[&d.model.display()])
    );
    if let Some(m) = &d.mmproj {
        println!("mmproj: {}", m.display());
    }
    if let Some((k, p)) = &d.draft {
        println!("{}: {}", k.label(), p.display());
    }

    // Re-read: another process may have added a model profile during the transfer.
    let existing = taken_ids_and_names();
    // The placement the --list rows show, from the downloaded headers on this
    // machine (`hf_fit::placement`); left to the fit without a GPU estimate.
    let budget = machine_budget();
    let mut model_profile = hf::model_profile_from_download(&d, &existing, budget.as_ref());
    if let Some(id) = a.id {
        check_download_id(&id, &existing)?;
        model_profile.id = id.clone();
        model_profile.name = id;
    }
    let entry = a.instance_profile.as_deref();
    let refusal = hf::save_downloaded_profile(&model_profile, &models_dir, entry)
        .map_err(|e| anyhow::anyhow!("{}", e.text()))?;
    println!(
        "{}",
        strings::fill(
            "created-model-profile-in",
            &[
                &model_profile.name,
                &config_path(ConfigFile::Models).display()
            ]
        )
    );
    // The placement the fit found: into the entry when one was named, printed
    // as advice when not, and said again when the entry was refused, so the
    // user learns the profile is there with no placement.
    match (entry, &refusal) {
        (Some(profile), None) => {
            if let Some((keys, note)) = placement_parts(&model_profile) {
                println!(
                    "{}",
                    strings::fill("placement-in-entry", &[&profile, &keys, &note])
                );
            }
        }
        (Some(profile), Some(e)) => {
            println!(
                "{}",
                strings::fill(
                    "download-entry-refused",
                    &[&profile, &model_profile.name, &e.text()],
                )
            );
        }
        (None, _) => {
            if let Some(line) = placement_line(&model_profile) {
                println!("{line}");
                println!("{}", strings::t("placement-advice"));
            }
        }
    }
    Ok(())
}

/// This machine's budget for the fit's estimate; a test sets its own.
fn machine_budget() -> Option<crate::hf_fit::Budget> {
    #[cfg(test)]
    if let Some(budget) = tests::p35_budget_override() {
        return budget;
    }
    crate::hf_fit::budget(&crate::devices::list(), crate::hf_fit::system_ram_total())
}

/// `model-profile fit <path>`: read a local file's GGUF headers and print the
/// placement the download's estimate would give it on this machine. It makes
/// no manager call and saves nothing: the profile is derived, printed and
/// dropped, the pool and the instance profiles are left alone.
fn run_model_profile_fit(path: &std::path::Path) -> Result<()> {
    // The file IS the input: one the header reader cannot parse (junk, or no
    // file at all) ends the command naming the path. A download tolerates an
    // unreadable header (the placement is then left out and the profile comes
    // from the download flow); here there is nothing to derive from, so the
    // pure header read gates the verb. The engine's own FFI read
    // (`gguf::read_model_info`, inside the derive) is no gate: without the
    // engine lib it answers None and the fit tolerates that, as the download
    // does.
    pai_core::gguf_shape::local_shape(path).map_err(|e| {
        anyhow::anyhow!(strings::fill("fit-file-unreadable", &[&path.display(), &e]))
    })?;
    let d = crate::hf::Downloaded {
        repo: String::new(),
        project_url: String::new(),
        model: path.to_path_buf(),
        mmproj: None,
        draft: None,
    };
    let budget = machine_budget();
    let model_profile = crate::hf::model_profile_from_download(&d, &[], budget.as_ref());
    for line in fit_lines(&model_profile) {
        println!("{line}");
    }
    Ok(())
}

/// The placement keys and the note of a derived model profile (pure):
/// `None` when the download left the placement to the fit, so there is
/// nothing to say. `placement_line` prints them, the entry's line names the
/// instance profile they went to.
fn placement_parts(p: &model_profiles::ModelProfile) -> Option<(String, String)> {
    if p.placement_note.is_empty() {
        return None;
    }
    let num = |k: &str, v: Option<i32>| v.map(|v| format!("{k} = {v}"));
    let text = |k: &str, v: &str| (!v.is_empty()).then(|| format!("{k} = {v}"));
    let keys: Vec<String> = [
        text("device", &p.device),
        text("tensor-split", &p.tensor_split),
        num("n-cpu-moe", p.n_cpu_moe),
        num("n-gpu-layers", p.n_gpu_layers),
        num("ctx-size", p.ctx_size),
        text("device-draft", &p.device_draft),
        text("mmproj-device", &p.mmproj_device),
        (p.mmproj_offload == Some(false) && !p.mmproj.is_empty())
            .then(|| "mmproj-offload = false".to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    Some((keys.join(", "), p.placement_note.clone()))
}

/// `Placement: device = ROCm1,CUDA0, tensor-split = 26,23, ctx-size = 32768
/// (estimated at download ...)`: the placement keys a derived model profile got, and
/// its note (pure); `None` when the download left them to the fit.
fn placement_line(p: &model_profiles::ModelProfile) -> Option<String> {
    let (keys, note) = placement_parts(p)?;
    Some(strings::fill("placement-line", &[&keys, &note]))
}

/// `model-profile fit`'s print (pure): one `key = value` line per placement
/// key the profile carries (`checks::PLACEMENT_KEYS`, read in the profile's
/// fields; unset keys print no line), then the note's line. Without a
/// placement (no GPU budget) the one line the download prints, the estimate
/// being unavailable.
fn fit_lines(p: &model_profiles::ModelProfile) -> Vec<String> {
    if p.placement_note.is_empty() {
        return vec![strings::fill(
            "placement-estimate-unavailable",
            &[&crate::hf_fit::no_gpu()],
        )];
    }
    let text = |v: &str| (!v.is_empty()).then(|| v.to_string());
    let num = |v: Option<i32>| v.map(|v| v.to_string());
    let flag = |v: Option<bool>| v.map(|v| v.to_string());
    let mut out: Vec<String> = Vec::new();
    for key in pai_core::checks::PLACEMENT_KEYS {
        let v = match *key {
            "device" => text(&p.device),
            "split-mode" => text(&p.split_mode),
            "tensor-split" => text(&p.tensor_split),
            "override-tensor" => text(&p.override_tensor),
            "n-gpu-layers" => num(p.n_gpu_layers),
            "n-cpu-moe" => num(p.n_cpu_moe),
            "n-cpu-ffn" => num(p.n_cpu_ffn),
            "moe-cache-mib" => num(p.moe_cache_mib),
            "moe-cache-cpu-share" => p.moe_cache_cpu_share.map(|v| v.to_string()),
            "op-offload" => flag(p.op_offload),
            "repack" => flag(p.repack),
            "no-host" => p.no_host.then(|| "true".to_string()),
            "lazy-mode" => text(&p.lazy_mode),
            "load-mode" => text(&p.load_mode),
            "fit" => p.fit.then(|| "true".to_string()),
            "fit-ctx" => num(p.fit_ctx),
            "fit-target" => text(&p.fit_target),
            "device-draft" => text(&p.device_draft),
            "n-gpu-layers-draft" => num(p.n_gpu_layers_draft),
            "mmproj-device" => text(&p.mmproj_device),
            // `false` alone says the encoder was counted on the CPU; the key
            // does nothing without a projector, so a profile without one
            // prints no line (the download's own rule, `placement_parts`).
            "mmproj-offload" => (p.mmproj_offload == Some(false) && !p.mmproj.is_empty())
                .then(|| "false".to_string()),
            "ctx-size" => num(p.ctx_size),
            "parallel" => num(p.parallel),
            "kv-unified" => flag(p.kv_unified),
            "kv-unified-per-slot" => num(p.kv_unified_per_slot),
            "batch-size" => num(p.batch_size),
            "ubatch-size" => num(p.ubatch_size),
            "cache-type-k" => text(&p.cache_type_k),
            "cache-type-v" => text(&p.cache_type_v),
            "flash-attn" => flag(p.flash_attn),
            "cache-ram" => num(p.cache_ram),
            "ctx-checkpoints" => num(p.ctx_checkpoints),
            "checkpoint-min-step" => num(p.checkpoint_min_step),
            "spec-draft-n-ubatch" => num(p.spec_draft_n_ubatch),
            "spec-draft-type-k" => text(&p.spec_draft_type_k),
            "spec-draft-type-v" => text(&p.spec_draft_type_v),
            "load-on-startup" => p.load_on_startup.then(|| "true".to_string()),
            // The keys a fit's own derived profile never sets: the estimate
            // fills the nine arms above alone.
            _ => None,
        };
        if let Some(v) = v {
            out.push(format!("{key} = {v}"));
        }
    }
    out.push(p.placement_note.clone());
    out
}

/// The listing as `model-profile download` prints it (pure): `repo @ commit`, then
/// one row per quantization (`*` on llama.cpp's default: tag, size, path,
/// sidecars). With `fit` (the `--list` estimate: the machine's budget, each
/// row's shape, or why it is missing, and the extras each row counts, the
/// mmproj and drafter the download would bring; a missing one counts
/// nothing) every row gets its placement line under it, and the report ends
/// with what the estimates assume and the recommended quantization
/// (`hf_fit::recommend`).
fn list_report(
    l: &crate::hf::Listing,
    fit: Option<(
        &crate::hf_fit::Budget,
        &[crate::hf_fit::ShapeResult],
        &[crate::hf_fit::Extras],
    )>,
) -> Vec<String> {
    use crate::{hf, hf_fit};
    let none = hf_fit::Extras::default();
    let estimates: Vec<Option<(hf_fit::Estimate, u64)>> = match fit {
        Some((b, shapes, extras)) => (0..l.candidates.len())
            .map(|i| match shapes.get(i) {
                Some(Ok(s)) => Some((
                    hf_fit::estimate_with(s, b, extras.get(i).unwrap_or(&none)),
                    s.ctx,
                )),
                _ => None,
            })
            .collect(),
        None => Vec::new(),
    };
    let rows: Vec<hf_fit::Row> = l
        .candidates
        .iter()
        .enumerate()
        .map(|(i, c)| hf_fit::Row {
            tag: &c.tag,
            size: c.size,
            estimate: estimates.get(i).and_then(|e| e.as_ref().map(|e| &e.0)),
        })
        .collect();
    let rec = if fit.is_some() {
        hf_fit::recommend(&rows)
    } else {
        None
    };
    let mut out = vec![format!(
        "{} @ {}",
        l.repo,
        &l.commit[..12.min(l.commit.len())]
    )];
    for (i, c) in l.candidates.iter().enumerate() {
        let mark = if i == l.default { "*" } else { " " };
        let mut extra: Vec<String> = Vec::new();
        if c.shards.len() > 1 {
            extra.push(strings::fill("shards", &[&c.shards.len()]));
        }
        if c.mmproj.is_some() {
            extra.push("mmproj".into());
        }
        for s in hf::Sidecar::ALL {
            if c.sidecar(s).is_some() {
                extra.push(s.label().into());
            }
        }
        let extra = if extra.is_empty() {
            String::new()
        } else {
            format!("  [{}]", extra.join(", "))
        };
        out.push(format!(
            "{mark} {:<12} {:>10}  {}{extra}",
            c.tag,
            hf::format_size(c.size),
            c.primary().path
        ));
        if let Some((_, shapes, _)) = fit {
            let label = match (&estimates[i], shapes.get(i)) {
                (Some((e, ctx)), _) => hf_fit::estimate_label(e, *ctx),
                (None, Some(Err(m))) => strings::fill("estimate-unavailable", &[&m]),
                (None, _) => strings::t("estimate-missing"),
            };
            let reason = rec
                .as_ref()
                .filter(|r| r.index == i)
                .map(|r| r.reason.as_str());
            out.push(format!("    {}", hf_fit::detail_line(&label, reason)));
        }
    }
    if let Some((b, _, _)) = fit {
        out.push(format!("{}.", hf_fit::basis_label(b)));
        out.push(match &rec {
            Some(r) => strings::fill("recommended-here", &[&l.candidates[r.index].tag, &r.reason]),
            None => hf_fit::none_recommended(),
        });
    }
    out
}

/// What `model-profile download <words>` prints (pure): a header, one aligned row
/// per repository (`org/repo`, downloads over the last 30 days, the model
/// marker when the search knows it (`MoE 30.5B`, `dense 8.2B`), the quant
/// tags, the sidecars, gated/private), and how to go on.
fn search_report(query: &str, hits: &[crate::hf::SearchHit]) -> Vec<String> {
    use crate::hf;
    if hits.is_empty() {
        return vec![strings::fill("results-none", &[&query])];
    }
    let mut out = vec![strings::fill("gguf-repositories-heading", &[&query])];
    let width = hits.iter().map(|h| h.repo.len()).max().unwrap_or(0);
    let kinds: Vec<String> = hits
        .iter()
        .map(|h| hf::kind_label(h.kind, h.params).unwrap_or_default())
        .collect();
    let kind_width = kinds.iter().map(String::len).max().unwrap_or(0);
    for (h, kind) in hits.iter().zip(&kinds) {
        let quants = if h.quants.is_empty() {
            strings::t("no-gguf-model-file")
        } else {
            h.quants.join(" ")
        };
        let mut extra: Vec<&str> = Vec::new();
        if h.mmproj {
            extra.push("mmproj");
        }
        extra.extend(h.drafters.iter().map(|s| s.label()));
        let extra = if extra.is_empty() {
            String::new()
        } else {
            format!("  [{}]", extra.join(", "))
        };
        let access = match (h.gated, h.private) {
            (true, true) => strings::t("access-gated-private"),
            (true, false) => strings::t("access-gated"),
            (false, true) => strings::t("access-private"),
            (false, false) => String::new(),
        };
        let kind = if kind_width == 0 {
            String::new()
        } else {
            format!("{kind:<kind_width$}  ")
        };
        out.push(format!(
            "  {:<width$}  {:>7}  {kind}{quants}{extra}{access}",
            h.repo,
            hf::format_count(h.downloads)
        ));
    }
    out.push(strings::t("pick-a-repository"));
    out
}

fn set_model_profile_enabled(id: &str, enabled: bool) -> Result<()> {
    // The switch is retired under the manager (IP7f): its pool is one file and
    // the manager refuses `models.ini.disabled`, so there is nothing to move a
    // section to, said before anything is read or written. macOS (`Direct`)
    // keeps the per-user pair of files and the switch as today.
    if !server_control::profile_has_switch(server_control::backend().kind()) {
        bail!("{}", strings::t("model-profile-switch-retired"));
    }
    let l = find_listed(id)?;
    let real_id = l.model_profile.id;
    if l.enabled == enabled {
        let already = if enabled {
            strings::fill("model-profile-already-on", &[&real_id])
        } else {
            strings::fill("model-profile-already-off", &[&real_id])
        };
        println!("{already}");
        return Ok(());
    }
    model_profiles::set_enabled(&real_id, enabled)
        .with_context(|| strings::t("switch-model-profile-failed"))?;
    let switched = if enabled {
        strings::fill("model-profile-switched-on", &[&real_id])
    } else {
        strings::fill("model-profile-switched-off", &[&real_id])
    };
    println!("{switched}");
    // The router reads models.ini once, at launch.
    if crate::server_control::backend().is_running() {
        println!("{}", strings::t("restart-to-apply"));
    }
    Ok(())
}

// ── Instance profile commands ─────────────────────────────────────────────

/// The `instance-profile` verbs (ARCHITECTURE.md "Instance profiles", IP7d).
/// The pool is the manager's, shared with the configurator and the web UI, so
/// nothing is read from a file and nothing is written to one: each verb asks
/// the manager, and `Direct` answers that no manager is there.
fn run_instance_profile(c: InstanceProfileCmd) -> Result<()> {
    let b = server_control::backend();
    match c {
        InstanceProfileCmd::List => {
            let names = profile_names(b)?;
            for p in b.instance_profile_list().map_err(refused)? {
                let models = if p.entries.is_empty() {
                    String::from("-")
                } else {
                    p.entries
                        .iter()
                        .map(|m| name_of(&names, "model", m))
                        .collect::<Vec<_>>()
                        .join(",")
                };
                let cells = [
                    name_of(&names, "instance", &p.id),
                    name_of(&names, "server", &p.server_profile),
                    models,
                ];
                println!("{}", cells.join("  "));
            }
            Ok(())
        }
        InstanceProfileCmd::Show { id } => {
            // The pool's text, kept to this profile: its own section, and the
            // entry section of every model profile it lists. The sections show
            // names, the name keys are left out, and a server profile reference
            // shows as that profile's name.
            let names = profile_names(b)?;
            let id = profile_of(&names, "instance", &id)?;
            let pool = b.instance_profile_detail(&id).map_err(refused)?.revision;
            for s in pai_core::ini::parse_sections(&pool) {
                if s.id != id && !s.id.starts_with(&format!("{id}/")) {
                    continue;
                }
                let header = match s.id.split_once('/') {
                    Some((profile, model)) => format!(
                        "{}/{}",
                        name_of(&names, "instance", profile),
                        name_of(&names, "model", model)
                    ),
                    None => name_of(&names, "instance", &s.id),
                };
                println!("[{header}]");
                for (k, v) in s.keys {
                    if k.eq_ignore_ascii_case(pai_core::profile_ids::SERVER_PROFILE_KEY) {
                        println!("{} = {}", k, name_of(&names, "server", &v));
                    } else if !pai_core::profile_ids::is_name_key(&k) {
                        println!("{} = {}", k, v);
                    }
                }
            }
            Ok(())
        }
        InstanceProfileCmd::Create {
            id,
            server,
            from,
            model_profile,
        } => {
            // One create takes one source: the parse refuses the pair and the
            // absence, so a command that runs names exactly one of the two
            // (CP2: brief 26 CP.0, the same rule the bff answers 422 for). The
            // source is resolved by name first; the manager draws the id.
            let names = profile_names(b)?;
            let line = match (server, from) {
                (Some(server), None) => {
                    let server = profile_of(&names, "server", &server)?;
                    b.create_instance_profile_named(&id, &server, "")
                        .map_err(refused)?;
                    let shown = name_of(&names, "server", &server);
                    strings::fill("instance-profile-created", &[&id, &shown])
                }
                (None, Some(from)) => {
                    // The manager's copy, byte for byte through its own verb:
                    // the CLI reads no pool, so the source's keys never cross.
                    let from = profile_of(&names, "instance", &from)?;
                    if model_profile.is_empty() {
                        b.create_instance_profile_named(&id, "", &from)
                            .map_err(refused)?;
                    } else {
                        // S20b: the copy carries only the model profiles
                        // named, each resolved as the positional args are, the
                        // list as given and the manager renders the source's
                        // order.
                        let carry: Vec<String> = model_profile
                            .iter()
                            .map(|m| profile_of(&names, "model", m))
                            .collect::<Result<Vec<_>>>()?;
                        let carry: Vec<&str> = carry.iter().map(String::as_str).collect();
                        b.create_instance_profile_named_carrying(&id, "", &from, &carry)
                            .map_err(refused)?;
                    }
                    let shown = name_of(&names, "instance", &from);
                    strings::fill("instance-profile-copied", &[&id, &shown])
                }
                _ => unreachable!("the parse leaves exactly one source"),
            };
            println!("{line}");
            Ok(())
        }
        InstanceProfileCmd::Delete { id } => {
            let names = profile_names(b)?;
            let id = profile_of(&names, "instance", &id)?;
            b.delete_instance_profile(&id).map_err(refused)?;
            let shown = name_of(&names, "instance", &id);
            println!("{}", strings::fill("instance-profile-deleted", &[&shown]));
            Ok(())
        }
        InstanceProfileCmd::Server { id, server } => {
            let names = profile_names(b)?;
            let id = profile_of(&names, "instance", &id)?;
            let server = profile_of(&names, "server", &server)?;
            let a = b
                .set_instance_profile_server(&id, &server)
                .map_err(refused)?;
            print_affected(b, &a);
            Ok(())
        }
        InstanceProfileCmd::Add {
            profile,
            model,
            name,
            from_profile,
            from_model,
        } => {
            let names = profile_names(b)?;
            let profile = profile_of(&names, "instance", &profile)?;
            let model = profile_of(&names, "model", &model)?;
            // The parse keeps the pair together (both or neither), so either
            // both sources resolve by name or id and the entry is copied, or
            // the plain add runs (S17d). The manager resolves the source entry.
            let (from_profile, from_model) = match (from_profile, from_model) {
                (Some(from_profile), Some(from_model)) => (
                    profile_of(&names, "instance", &from_profile)?,
                    entry_arg(&names, &from_model)?,
                ),
                (None, None) => (String::new(), String::new()),
                _ => unreachable!("the parse requires the pair together"),
            };
            let (shadow_name, id, a) = b
                .add_instance_profile_shadow_default(
                    &profile,
                    &model,
                    name.as_deref(),
                    &from_profile,
                    &from_model,
                )
                .map_err(refused)?;
            println!(
                "{}",
                strings::fill("instance-profile-shadow-id", &[&id, &shadow_name])
            );
            print_affected(b, &a);
            Ok(())
        }
        InstanceProfileCmd::Remove { profile, model } => {
            let names = profile_names(b)?;
            let profile = profile_of(&names, "instance", &profile)?;
            let model = entry_arg(&names, &model)?;
            // A name that several entries answer to removes nothing: refused
            // here, naming them (STEP 31 review 3). A model profile's id is one
            // model and goes to the manager as it is, with no pool read.
            if !names.iter().any(|p| p.kind == "model" && p.id == model) {
                let info = b.instance_profile_detail(&profile).map_err(refused)?;
                if let pai_core::instance_profiles::EntryMatch::Several(ids) =
                    pai_core::instance_profiles::resolve_entry(&info.revision, &profile, &model)
                {
                    return Err(several_shadows(ids));
                }
            }
            let a = b
                .remove_instance_profile_model(&profile, &model)
                .map_err(refused)?;
            print_affected(b, &a);
            Ok(())
        }
        InstanceProfileCmd::Placement {
            profile,
            model,
            changes,
        } => {
            // The identity keys are the model's own (STEP 31 review 3): an empty
            // value would drop them from the entry, so it is refused before any
            // read or send.
            for change in &changes {
                let (key, value) = split_placement(change)?;
                if value.is_empty()
                    && (key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS)
                        || pai_core::profile_ids::is_name_key(&key))
                {
                    return Err(refused(pai_core::client::ClientError::Invalid(
                        pai_core::checks::Refusal {
                            key: "model-profile-stay-key",
                            values: vec![key],
                        },
                    )));
                }
            }
            let names = profile_names(b)?;
            let profile = profile_of(&names, "instance", &profile)?;
            let given = model.clone();
            let model = entry_arg(&names, &model)?;
            // The entry as the pool has it, edited, sent whole with that text
            // as the revision: a pool that moved under this command is the
            // manager's `Changed`, reported and never retried.
            let info = b.instance_profile_detail(&profile).map_err(refused)?;
            // The entry the argument names (STEP 31): a Shadow's id or name, or
            // the model of one Shadow; a model the profile holds no entry of is
            // left to the manager's own refusal.
            let matched = [&given, &model]
                .into_iter()
                .map(|arg| {
                    pai_core::instance_profiles::resolve_entry(&info.revision, &profile, arg)
                })
                .find(|m| *m != pai_core::instance_profiles::EntryMatch::None);
            let entry_id = match matched {
                Some(pai_core::instance_profiles::EntryMatch::One(id)) => id,
                Some(pai_core::instance_profiles::EntryMatch::Several(ids)) => {
                    return Err(several_shadows(ids))
                }
                _ => {
                    return Err(refused(pai_core::client::ClientError::Invalid(
                        pai_core::checks::Refusal {
                            key: "no-instance-profile-model",
                            values: vec![profile.clone(), given.clone()],
                        },
                    )))
                }
            };
            // The identity keys (`same-as` and the names) stay as the manager
            // has them: the manager keeps them, and the entry sent leaves them
            // out, the filter below dropping them from the pool's values.
            let mut entry: Vec<(String, String)> =
                pai_core::ini::section_keys(&info.revision, &format!("{profile}/{entry_id}"))
                    .into_iter()
                    .filter(|(key, _)| {
                        !key.eq_ignore_ascii_case(pai_core::instance_profiles::SAME_AS)
                            && !pai_core::profile_ids::is_name_key(key)
                    })
                    .collect();
            for change in &changes {
                let (key, value) = split_placement(change)?;
                set_entry_key(&mut entry, key, value);
            }
            let a = b
                .set_instance_profile_model(&profile, &entry_id, &entry, &info.revision)
                .map_err(refused)?;
            print_affected(b, &a);
            Ok(())
        }
    }
}

/// The names of the profiles the manager holds. A verb that takes a profile by
/// name reads them once, then resolves every argument from them (V4a).
fn profile_names(b: &server_control::Backend) -> Result<Vec<pai_core::client::ProfileName>> {
    b.profile_names().map_err(refused)
}

/// The profile of `kind` that `given` names, from the names `profile_names`
/// read (V4a).
fn profile_of(names: &[pai_core::client::ProfileName], kind: &str, given: &str) -> Result<String> {
    server_control::resolve_profile(kind, given, names).map_err(|e| anyhow::anyhow!("{e}"))
}

/// The model argument of an entry verb (STEP 31): the model profile's id or name
/// it resolves to. Several model profiles of that name are refused here, naming
/// each id. Any other argument is given on as it is: a Shadow's id or served name
/// is in the instance profile's rows, not in the names, so the entry is resolved
/// from the pool the verb reads (`resolve_entry`), and the manager refuses what
/// the pool does not hold.
fn entry_arg(names: &[pai_core::client::ProfileName], given: &str) -> Result<String> {
    match profile_of(names, "model", given) {
        Ok(id) => Ok(id),
        Err(e) => {
            let wanted = given.trim();
            let several = names
                .iter()
                .filter(|p| p.kind == "model" && p.name.trim().eq_ignore_ascii_case(wanted))
                .count()
                > 1;
            if several {
                Err(e)
            } else {
                Ok(given.to_string())
            }
        }
    }
}

/// What a profile of `kind` shows as: its name, or its id where it has none
/// (V4a).
fn name_of(names: &[pai_core::client::ProfileName], kind: &str, id: &str) -> String {
    names
        .iter()
        .find(|p| p.kind == kind && p.id == id && !p.name.is_empty())
        .map_or_else(|| id.to_string(), |p| p.name.clone())
}

/// The instance `given` names, from the record the manager answers (V4a).
fn instance_of(b: &server_control::Backend, given: &str) -> Result<String> {
    let instances = b.instances().map_err(refused)?;
    server_control::resolve_instance(Some(given), &instances).map_err(|e| anyhow::anyhow!("{e}"))
}

/// The word for an instance's state; one not known or not read is "unknown".
fn state_text(
    state: Result<pai_core::client::InstanceState, pai_core::client::ClientError>,
) -> String {
    use pai_core::client::InstanceState;
    strings::t(match state {
        Ok(InstanceState::Active) => "instance-state-running",
        Ok(InstanceState::Activating) => "instance-state-starting",
        Ok(InstanceState::Deactivating) => "instance-state-stopping",
        Ok(InstanceState::Inactive) => "instance-state-stopped",
        Ok(InstanceState::Failed) => "instance-state-failed",
        Ok(InstanceState::Other(_)) | Err(_) => "unknown",
    })
}

/// The `instance` verbs (ARCHITECTURE.md "Commands and their manager methods",
/// IP7e). The record of the instances is the manager's, shared with the web
/// UI, so nothing is read from a file and nothing is written to one: each verb
/// asks the manager, and `Direct` answers there that no manager is there. The
/// two writes send the text they have just read as the revision, so a record
/// that moved under the command is the manager's `Changed`, reported and never
/// retried.
fn run_instance(c: InstanceCmd) -> Result<()> {
    let b = server_control::backend();
    match c {
        InstanceCmd::List => {
            let names = profile_names(b)?;
            for i in b.instances().map_err(refused)? {
                let profile = i
                    .instance_profile
                    .map_or_else(|| "-".into(), |p| name_of(&names, "instance", &p));
                let mut cells = vec![i.display, profile];
                // The bind choice wins over a named host, as at launch.
                let host = match i.bind.as_str() {
                    "" => i.hostname,
                    "all" => Some(strings::t("instance-list-bind-all")),
                    _ => Some(i.bind),
                };
                cells.push(address_text(host.as_deref(), i.port));
                cells.push(state_text(b.instance_status(&i.id)));
                if i.pending_restart {
                    cells.push(strings::t("instance-list-restart"));
                }
                if let Some(r) = &i.reason {
                    cells.push(reason_text(&r.key, &r.args));
                }
                println!("{}", cells.join("  "));
                // BLs4 (ARCHITECTURE.md, the BLs design, step 5): the reason of
                // a failed run, on an indented line under its row. The reason is
                // asked per instance (the bus's row carries none), and the
                // manager answers it only for a unit that is failed; a reason
                // that cannot be read is no line, and the list is answered.
                if let Ok(Some(reason)) = b.instance_failure(&i.id) {
                    let text = match &reason {
                        pai_core::unit_failure::FailureReason::Line(text) => text.clone(),
                        pai_core::unit_failure::FailureReason::Keyed { key, args } => {
                            reason_text(key, args)
                        }
                    };
                    println!("  {text}");
                }
            }
            Ok(())
        }
        InstanceCmd::Profile { id, profile } => {
            // The profile and the instance are resolved before anything is
            // written. The pool's text, read for its revision: the switch
            // points the instance at a profile the pool has, and a pool that
            // moved under this command is refused.
            let names = profile_names(b)?;
            let profile = profile_of(&names, "instance", &profile)?;
            let pool = b
                .instance_profile_detail(&profile)
                .map_err(refused)?
                .revision;
            let id = instance_of(b, &id)?;
            let a = b
                .set_instance_profile(&id, &profile, &pool)
                .map_err(refused)?;
            print_affected(b, &a);
            Ok(())
        }
        InstanceCmd::Group { id, group } => {
            let id = instance_of(b, &id)?;
            b.set_instance_group(&id, group.as_deref().unwrap_or(""))
                .map_err(refused)
        }
        InstanceCmd::GatewayStart { id, state } => {
            let id = instance_of(b, &id)?;
            b.set_instance_gateway_start(&id, state == OnOff::On)
                .map_err(refused)
        }
        InstanceCmd::Address(a) => {
            // The instance is resolved first. The record, read once: its text
            // is the revision, and the host the caller left out is the one the
            // record holds (an empty host is what takes the record's key away).
            let id = instance_of(b, &a.id)?;
            let record = b.instances_record(&id).map_err(refused)?;
            let aff = match a.bind.as_deref() {
                // The bind choice (BL5): the port as typed, or the one the
                // manager draws from the node's range.
                Some(bind) => {
                    let (port, dynamic) = if a.dynamic_port {
                        (String::new(), true)
                    } else {
                        (a.port.map(|p| p.to_string()).unwrap_or_default(), false)
                    };
                    b.set_instance_bind(&id, bind, &port, dynamic, &record)
                }
                None => {
                    let held = |key: &str| {
                        pai_core::ini::section_keys(&record, &id)
                            .into_iter()
                            .find(|(k, _)| k == key)
                            .map(|(_, v)| v)
                            .unwrap_or_default()
                    };
                    let port = a
                        .port
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| held("Port"));
                    // The port alone on a bind choice goes with the choice:
                    // the address verb's empty host would take it away.
                    let bind = held("Bind");
                    let port_alone = a.host.is_none() && !a.clear_host;
                    if port_alone && !bind.is_empty() {
                        b.set_instance_bind(&id, &bind, &port, false, &record)
                    } else {
                        let host = match (a.host, a.clear_host) {
                            (_, true) => String::new(),
                            (host, false) => host.unwrap_or_else(|| held("Hostname")),
                        };
                        b.set_instance_address(&id, &host, &port, &record)
                    }
                }
            }
            .map_err(refused)?;
            print_affected(b, &aff);
            Ok(())
        }
    }
}

/// An instance's address as one cell: `host:port`, the port alone where no
/// host is named (IP7e).
fn address_text(host: Option<&str>, port: u16) -> String {
    match host {
        Some(h) if !h.is_empty() => format!("{h}:{port}"),
        _ => port.to_string(),
    }
}

/// `pai strata`: the import prints what it made and dropped, or refuses with what it undid.
fn run_strata(c: StrataCmd) -> Result<()> {
    match c {
        StrataCmd::Import { conf } => {
            if !cfg!(target_os = "linux") {
                return Err(refused(pai_core::client::ClientError::Invalid(
                    pai_core::checks::Refusal {
                        key: "not-on-this-os",
                        values: Vec::new(),
                    },
                )));
            }
            match strata_import::import(std::path::Path::new(&conf)) {
                Ok(lines) => {
                    for line in lines {
                        println!("{line}");
                    }
                    Ok(())
                }
                Err(lines) => bail!("{}", lines.join("\n")),
            }
        }
    }
}

/// A refusal of the manager, in the words the manager and the client agree on
/// (`ClientError::text`): the pool's checks answer keyed refusals, the
/// transport answers `Unavailable`, and both reach the terminal as one line.
fn refused(e: pai_core::client::ClientError) -> anyhow::Error {
    anyhow::anyhow!("{}", e.text())
}

/// The refusal of an entry argument that several Shadows answer to (STEP 31):
/// `ids` are their ids, in the file's order.
fn several_shadows(ids: Vec<String>) -> anyhow::Error {
    refused(pai_core::client::ClientError::Invalid(
        pai_core::checks::Refusal {
            key: "instance-profile-model-several",
            values: ids,
        },
    ))
}

/// One `placement` argument as its key and its value: `key=value` writes the
/// key, `key=` removes it. Text with no `=` is refused, naming the form.
fn split_placement(change: &str) -> Result<(String, String)> {
    match change.split_once('=') {
        Some((key, value)) => Ok((key.trim().to_string(), value.trim().to_string())),
        None => bail!("{}", strings::fill("placement-needs-equals", &[&change])),
    }
}

/// Apply one `placement` change to an entry's keys, as the pool file has them:
/// a key that is there keeps its place, a new one with a value goes last, and
/// a key whose value is empty goes away (that is how `key=` reads).
fn set_entry_key(entry: &mut Vec<(String, String)>, key: String, value: String) {
    match entry.iter().position(|(k, _)| *k == key) {
        Some(at) if value.is_empty() => {
            entry.remove(at);
        }
        Some(at) => entry[at].1 = value,
        None if !value.is_empty() => entry.push((key, value)),
        None => {}
    }
}

/// What a write of the pool re-rendered: a running instance reads the text the
/// entry had when it started, so it has to restart for the change to reach it;
/// a row of the not-converged list is an instance the new text does not fit,
/// with the manager's reason. The manager answers which instances it rewrote:
/// every one is shown, the terminal naming the command to run.
fn print_affected(b: &server_control::Backend, a: &pai_core::client::Affected) {
    if a.running.is_empty() && a.not_converged.is_empty() {
        return;
    }
    // The manager answers ids; an instance shows by its display name, and by
    // its id where the record does not name it (V4a).
    let instances = b.instances().unwrap_or_default();
    let shown = |id: &str| {
        instances
            .iter()
            .find(|i| i.id == id)
            .map_or_else(|| id.to_string(), |i| i.display.clone())
    };
    for id in &a.running {
        let command = command_name(&shown(id), id);
        println!(
            "{}",
            strings::fill("instance-profile-running", &[&shown(id), &command])
        );
    }
    for row in &a.not_converged {
        println!(
            "{}",
            strings::fill(
                "instance-profile-not-converged",
                &[&shown(&row.instance), &reason_text(&row.key, &row.args)]
            )
        );
    }
}

/// The value a command takes for an instance: its display name when that is
/// plain text (ASCII letters, digits, spaces and `. _ : -`), else its id, so
/// no quote, `$` or backtick in a label reaches the shell (V4a).
fn command_name(display: &str, id: &str) -> String {
    let plain = !display.is_empty()
        && display
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " ._:-".contains(c));
    if plain {
        display.to_string()
    } else {
        id.to_string()
    }
}

/// The text of a keyed check that stopped an instance's pair: the row's key is
/// one of the checks' keys, with the values the check passed, and the strings
/// file this command reads gives the text.
fn reason_text(key: &str, args: &[String]) -> String {
    let args: Vec<&dyn std::fmt::Display> =
        args.iter().map(|a| a as &dyn std::fmt::Display).collect();
    strings::fill(key, &args)
}

// ── Control commands ────────────────────────────────────────────────────

/// Dump every loaded model's slot before a stop, printing what happened. Only
/// the client that kills llama-server saves: under the manager the instance
/// service saves the slot snapshots at its own stop, so a stop from the
/// command line asks for none of its own.
///
/// Deliberately infallible: a snapshot that cannot be written must NOT stop the
/// stop. Aborting a shutdown over a cache the user can rebuild by prefilling
/// would trade a recoverable loss for an unusable command. Silent when the
/// feature is off, which is the default.
fn snapshot_before_stop(server: &crate::server_control::Backend) {
    if !crate::server_control::client_saves_snapshots(server) {
        return;
    }
    let cfg = crate::server_cfg::load().unwrap_or_default();
    if !cfg.save_state_on_shutdown_or_default() {
        return;
    }
    println!("{}", strings::t("snapshot-saving"));
    let (saved, errors) = crate::slot_state::save_all(&cfg);
    for t in &saved {
        println!("{}", strings::fill("snapshot-saved-row", &[&t.describe()]));
    }
    for e in &errors {
        eprintln!("{}", strings::fill("snapshot-failed-row", &[&e]));
    }
}

/// Push the last shutdown's conversation back in after a start. Takes the config
/// `start()` ACTUALLY launched with, so a server that was already running is
/// never handed a stale snapshot over whatever it has been doing since.
///
/// Slow by nature (the proxied restore makes the router load the model, then
/// reads the KV cache off disk) and, like its twin above, never fatal: a server
/// that started is started whether or not the cache came back.
fn snapshot_after_start(
    cfg: &crate::server_cfg::ServerConfig,
    server: &crate::server_control::Backend,
) {
    // Under the manager the instance restores at its own start, so the
    // command line asks for nothing and prints nothing here.
    if !crate::server_control::client_saves_snapshots(server) {
        return;
    }
    if !cfg.save_state_on_shutdown_or_default() {
        return;
    }
    let known: Vec<String> = crate::model_profiles::load_all()
        .into_iter()
        .map(|p| p.name)
        .collect();
    println!("{}", strings::t("snapshot-restoring"));
    match crate::slot_state::restore_newest_with(cfg, &known, || server.is_running()) {
        Ok(Some(t)) => println!("{}", strings::fill("snapshot-restored", &[&t.describe()])),
        // Nothing on disk: the ordinary first-run state, not worth a line.
        Ok(None) => {}
        Err(e) => eprintln!("{}", strings::fill("snapshot-not-restored", &[&e])),
    }
}

fn run_config(c: ConfigCmd) -> Result<()> {
    match c {
        ConfigCmd::Import => {
            let b = crate::server_control::backend();
            let done = crate::migration::import_user_config(b, &crate::paths::config_dir());
            let mut lines = done.lines(b);
            let refusal = done.refused.is_some().then(|| lines.pop()).flatten();
            for line in lines {
                println!("{line}");
            }
            match refusal {
                Some(text) => Err(anyhow::anyhow!(text)),
                None => Ok(()),
            }
        }
    }
}

fn run_control(c: ControlCmd) -> Result<()> {
    run_control_with(c, crate::server_control::backend())
}

/// `run_control` on `server`, the backend that runs llama-server.
fn run_control_with(c: ControlCmd, server: &crate::server_control::Backend) -> Result<()> {
    use crate::runstate;
    // The lines name the engine the chosen instance runs (`Direct` runs llama.cpp).
    let strata = server.instances().is_ok_and(|rows| {
        let id = server.instance_id();
        rows.iter()
            .any(|i| i.id == id && i.engine == pai_core::engine::Engine::Strata.name())
    });
    let line = |plain: &'static str, strata_key: &'static str| {
        strings::t(if strata { strata_key } else { plain })
    };
    // The manager only queues a start: just `Direct` knows the server started.
    let direct = matches!(server, crate::server_control::Backend::Direct);
    match c {
        ControlCmd::Start => {
            match server.start() {
                Ok(Some(cfg)) => {
                    let text = if direct {
                        strings::t("server-started")
                    } else {
                        line("server-starting", "server-starting-strata")
                    };
                    println!("{text}");
                    snapshot_after_start(&cfg, server);
                }
                Ok(None) => println!("{}", strings::t("server-already-running")),
                Err(e) => anyhow::bail!(strings::fill("start-failed", &[&e])),
            }
            Ok(())
        }
        ControlCmd::Stop => {
            snapshot_before_stop(server);
            if !server.stop().map_err(anyhow::Error::msg)? {
                anyhow::bail!(strings::fill(
                    "stop-failed",
                    &[&runstate::STOP_GRACE.as_secs()]
                ));
            }
            println!("{}", line("server-stopped", "server-stopped-strata"));
            Ok(())
        }
        ControlCmd::Restart => {
            // The full round trip: the snapshot the stop writes is the one the
            // start below puts back, which is what makes a restart cheap on a
            // long conversation instead of a fresh multi-minute prefill. Under
            // the manager that save happens in the service's stop, before the
            // start (this command saves none of its own).
            snapshot_before_stop(server);
            match server.restart() {
                Ok(Some(cfg)) => {
                    let text = if direct {
                        strings::t("server-restarted")
                    } else {
                        line("server-restarting", "server-restarting-strata")
                    };
                    println!("{text}");
                    snapshot_after_start(&cfg, server);
                }
                Ok(None) => println!("{}", strings::t("server-already-running")),
                Err(e) => anyhow::bail!(strings::fill("restart-failed", &[&e])),
            }
            Ok(())
        }
    }
}

// The e2e phase below follows this module: `binding_lint` reads the CLI's print
// paths up to the test module (the `mod tests {` of a module inline in this
// file, its declaration here), and the phase's literals are test data.
#[cfg(test)]
#[allow(clippy::items_after_test_module)]
#[path = "cli_tests.rs"]
mod tests;

/// E2E phase (an isolated test of `src/tests/mod.rs`): the
/// `control` commands on the manager backend (a recording fake, with a
/// llama-server stand-in on a loopback port): each asks the manager for the
/// `default` instance; the command line sends NO snapshot request, because
/// under the manager the instance saves the slot snapshots at its own stop,
/// the conversation is put back AFTER the command's own start, and the
/// manager's errors reach the user as their own text.
#[cfg(test)]
pub(crate) fn cli_control_e2e() {
    use crate::server_control::fake::{self, FakeClient};
    use pai_core::client::{ClientError, InstanceState};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let log = fake::log();
    let port = fake::http_stub(&log);
    let state = dir.path().join("state");
    std::fs::create_dir_all(&state).expect("state dir");
    // The config: the default backend's (the stop's snapshot reads it) and
    // the manager's, which a start or restart reads back.
    let server_text = format!(
        "[Server]\nPort = {port}\nSaveStateOnShutdown = true\nStateDir = {}\n",
        state.display()
    );
    let server_ini = crate::paths::server_ini();
    std::fs::create_dir_all(server_ini.parent().unwrap()).expect("config dir");
    std::fs::write(&server_ini, &server_text).expect("server.ini");
    std::fs::write(
        crate::paths::models_ini(),
        "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
    )
    .expect("models.ini");
    let position = |entries: &[String], what: &str| {
        entries
            .iter()
            .position(|e| e.starts_with(what))
            .unwrap_or_else(|| panic!("no {what:?} in {entries:?}"))
    };
    const SNAPSHOT: &str = "GET /models";
    const RESTORE: &str = "POST /slots/0?action=restore";
    // What reached the llama-server stand-in (the manager's own records hold
    // no path).
    let served = |entries: &[String]| -> Vec<String> {
        entries
            .iter()
            .filter(|e| e.contains(" /"))
            .cloned()
            .collect()
    };

    // Stop: the manager's stop of default, and nothing at all sent to
    // llama-server: the instance saves the snapshots as it stops, a second
    // save here would write the same gigabytes twice.
    log.lock().unwrap().clear();
    fake::scoped(
        fake::backend(
            FakeClient::new(&log, InstanceState::Active)
                .with_instance("default", "default", port)
                .with_file(
                    "models.ini",
                    "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
                ),
        ),
        || run_control(ControlCmd::Stop),
    )
    .expect("stop");
    let entries = log.lock().unwrap().clone();
    assert!(
        served(&entries).is_empty(),
        "no snapshot request under the manager: {entries:?}"
    );
    // What the manager was asked (the stub's requests are `<METHOD> /...`).
    let asked: Vec<String> = fake::actions(&log)
        .into_iter()
        .filter(|e| !e.contains(" /"))
        .collect();
    assert_eq!(asked, ["stop default"]);

    // Start: the manager's start of default, and no restore: under the
    // manager the instance restores at its own start. The text that would
    // say so is pinned on the source by `the_cli_restores_snapshots_only_on_the_local_backend`.
    log.lock().unwrap().clear();
    fake::scoped(
        fake::backend(
            FakeClient::new(&log, InstanceState::Inactive)
                .with_instance("default", "default", port)
                .with_file(
                    "models.ini",
                    "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
                )
                .with_file("server@default.ini", &server_text),
        ),
        || run_control(ControlCmd::Start),
    )
    .expect("start");
    let entries = log.lock().unwrap().clone();
    position(&entries, "start default");
    assert!(
        !entries.iter().any(|e| e.starts_with(RESTORE)),
        "no restore request under the manager: {entries:?}"
    );

    // Already running: nothing started, nothing restored over a live slot.
    log.lock().unwrap().clear();
    fake::scoped(
        fake::backend(
            FakeClient::new(&log, InstanceState::Active)
                .with_instance("default", "default", port)
                .with_file(
                    "models.ini",
                    "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
                ),
        ),
        || run_control(ControlCmd::Start),
    )
    .expect("start when running");
    let entries = log.lock().unwrap().clone();
    assert!(
        !entries
            .iter()
            .any(|e| e == "start default" || e.starts_with(RESTORE)),
        "{entries:?}"
    );

    // Restart: the manager's restart, no restore request of the command's own
    // (the instance restores at its start), and no save request either.
    log.lock().unwrap().clear();
    fake::scoped(
        fake::backend(
            FakeClient::new(&log, InstanceState::Active)
                .with_instance("default", "default", port)
                .with_file(
                    "models.ini",
                    "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
                )
                .with_file("server@default.ini", &server_text),
        ),
        || run_control(ControlCmd::Restart),
    )
    .expect("restart");
    let entries = log.lock().unwrap().clone();
    position(&entries, "restart default");
    assert!(
        !entries.iter().any(|e| e.starts_with(SNAPSHOT)),
        "no snapshot save under the manager: {entries:?}"
    );
    assert!(
        !entries.iter().any(|e| e.starts_with(RESTORE)),
        "no restore request under the manager: {entries:?}"
    );
    assert!(
        !entries
            .iter()
            .any(|e| e == "stop default" || e == "start default"),
        "one restart, not a stop and a start: {entries:?}"
    );

    // The manager's errors: the command fails with the client's own text.
    for (cmd, e) in [
        (ControlCmd::Start, ClientError::Unavailable),
        (ControlCmd::Stop, ClientError::Unavailable),
        (ControlCmd::Restart, ClientError::Unavailable),
        (ControlCmd::Start, ClientError::NotAuthorized),
        (ControlCmd::Stop, ClientError::NotAuthorized),
        (ControlCmd::Restart, ClientError::NotAuthorized),
    ] {
        let label = format!("{cmd:?} {e:?}");
        let mut c = FakeClient::new(&log, InstanceState::Inactive)
            .with_instance("default", "default", port)
            .with_file(
                "models.ini",
                "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
            );
        c.fail_actions = Some(e.clone());
        if e == ClientError::Unavailable {
            c.fail_status = Some(e.clone());
        }
        match run_control_with(cmd, &fake::backend(c)) {
            Ok(()) => panic!("{label}: succeeded"),
            Err(err) => assert!(
                format!("{err:#}").contains(&e.text()),
                "{label}: {err:#} carries {:?}",
                e.text()
            ),
        }
    }
}

/// E2E phase (an isolated test of `src/tests/mod.rs`): `server
/// set` writes the manager's files through the seam and nothing under the
/// per-user config directory, a write the manager refuses fails the command
/// with the refusal's own text, which `main` prints on stderr before exiting
/// non-zero, and `model-profile enable` / `disable` are retired under the
/// manager (IP7f): refused with their cli.toml text, before any write.
#[cfg(test)]
pub(crate) fn cli_config_e2e() {
    use crate::server_control::fake::{self, FakeClient};
    use clap::Parser;
    use pai_core::client::{ClientError, InstanceState};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let user = crate::paths::config_dir();
    let cli = |args: &[&str]| Cli::try_parse_from(args).expect("parses");
    let nothing_per_user = |when: &str| {
        for name in ["server.ini", "models.ini", "models.ini.disabled"] {
            assert!(
                !user.join(name).exists(),
                "{when}: {name} written under the per-user config directory"
            );
        }
    };
    let log = fake::log();
    let seeded = || {
        FakeClient::new(&log, InstanceState::Inactive)
            .with_file("server@default.ini", "[Server]\nPort = 8080\n")
            .with_file(
                "models.ini",
                "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
            )
            .with_file(
                "models.ini.disabled",
                "[Qwen3.8-Flash-Next]\nmodel = /models/Qwen3.8-Flash-Next-IQ3_S.gguf\n",
            )
    };

    let c = seeded();
    let files = c.files.clone();
    let file = |name: &str| files.lock().unwrap().get(name).cloned().unwrap_or_default();
    fake::scoped(fake::backend(c), || {
        log.lock().unwrap().clear();
        // A key the server profile still owns: the address is the instance's
        // since IP7e, so the save is carried by a plain key.
        run(cli(&["x", "server", "set", "--log-verbosity", "3"])).expect("server set");
        assert_eq!(fake::writes(&log), ["write_file server@default.ini"]);
        assert_eq!(
            crate::server_cfg::from_text(&file("server@default.ini")).log_verbosity,
            Some(3)
        );
        nothing_per_user("server set");

        // IP7f: the model profile switch is retired under the manager:
        // `model-profile enable|disable` is refused with its cli.toml text,
        // before any write. macOS (Direct) keeps the switch: its tests are in
        // `tests/model_profile.rs`.
        for (verb, id) in [("disable", "Qwen3.8-27B"), ("enable", "Qwen3.8-Flash-Next")] {
            log.lock().unwrap().clear();
            let label = format!("model-profile {verb}");
            match run(cli(&["x", "model-profile", verb, id])) {
                Ok(()) => panic!("{label}: retired under the manager, succeeded"),
                Err(err) => {
                    let key = "model-profile-switch-retired";
                    let text = strings::t(key);
                    assert!(!text.starts_with(key), "cli.toml has no {key}");
                    let msg = format!("{err:#}");
                    assert!(
                        msg.contains(&text),
                        "{label}: {msg} carries the retired text"
                    );
                }
            }
            assert_eq!(
                fake::writes(&log),
                Vec::<String>::new(),
                "{label}: refused before any write"
            );
            assert!(
                file("models.ini").contains("[Qwen3.8-27B]")
                    && file("models.ini.disabled").contains("[Qwen3.8-Flash-Next]"),
                "{label}: the manager's files unchanged"
            );
            nothing_per_user(&label);
        }
    });

    // The key withheld from this caller: `server set` saves back a file
    // with no key, and asks the manager to keep its own; a key given with
    // --opencode-api-key is sent as given, nothing kept.
    {
        let c = FakeClient::new(&log, InstanceState::Inactive)
            .with_file(
                "server@default.ini",
                "[Server]\nPort = 8080\nOpencodeApiKey =\n",
            )
            .with_file(
                "models.ini",
                "[Qwen3.8-27B]\nmodel = /models/Qwen3.8-27B-Q8_0.gguf\n",
            );
        *c.withhold.lock().unwrap() = true;
        let files = c.files.clone();
        let file = || {
            files
                .lock()
                .unwrap()
                .get("server@default.ini")
                .cloned()
                .unwrap_or_default()
        };
        fake::scoped(fake::backend(c), || {
            log.lock().unwrap().clear();
            run(cli(&["x", "server", "set", "--log-verbosity", "3"])).expect("server set");
            assert_eq!(
                fake::writes(&log),
                [format!(
                    "write_file server@default.ini {}",
                    fake::KEEP_API_KEY
                )]
            );
            assert_eq!(crate::server_cfg::from_text(&file()).log_verbosity, Some(3));

            log.lock().unwrap().clear();
            run(cli(&[
                "x",
                "server",
                "set",
                "--opencode-api-key",
                "sk-typed-0000",
            ]))
            .expect("server set with a key");
            assert_eq!(fake::writes(&log), ["write_file server@default.ini"]);
            assert_eq!(
                crate::server_cfg::from_text(&file()).opencode_api_key,
                Some("sk-typed-0000".into())
            );
        });
    }

    // Refused: the command fails with the refusal's text, nothing written.
    // IP7f retired `model-profile enable` under the manager, so the only
    // write of this loop reaching the manager is the `server set` save.
    let refusal = pai_core::checks::Refusal {
        key: "not-whole-number-in-range",
        values: ["Port", "99999", "1", "65535"].map(String::from).to_vec(),
    };
    for e in [ClientError::Invalid(refusal), ClientError::NotAuthorized] {
        // The one command: IP7f retired `model-profile enable`, whose write
        // used to be the row's second element.
        let args = ["x", "server", "set", "--log-verbosity", "3"];
        let mut c = seeded();
        c.fail_write = Some(e.clone());
        let files = c.files.clone();
        let before = files.lock().unwrap().clone();
        let label = format!("{args:?} {e:?}");
        match fake::scoped(fake::backend(c), || run(cli(&args))) {
            Ok(()) => panic!("{label}: succeeded"),
            Err(err) => assert!(
                format!("{err:#}").contains(&e.text()),
                "{label}: {err:#} carries {:?}",
                e.text()
            ),
        }
        assert_eq!(*files.lock().unwrap(), before, "{label}: nothing changed");
        nothing_per_user(&label);
    }
}

/// E2E phase (an isolated test of `src/tests/mod.rs`): `server
/// set` refuses what the Server tab refuses, before anything is written, on
/// the manager backend (which would refuse some of it too) and on the direct
/// one (macOS, no manager), with the refusal's text; and stores the base URL
/// without its trailing `/` and `/v1`, the GUI's rule, so a stored `/v1` is
/// never appended twice.
#[cfg(test)]
pub(crate) fn cli_server_checks_e2e() {
    use crate::server_control::fake::{self, FakeClient};
    use crate::server_control::Backend;
    use clap::Parser;
    use pai_core::checks::Refusal;
    use pai_core::client::InstanceState;
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let parse = |args: &[&str]| {
        Cli::try_parse_from(args).unwrap_or_else(|e| panic!("{args:?} does not parse: {e}"))
    };
    let cpus = std::thread::available_parallelism()
        .expect("the CPU count")
        .get();
    let over = (cpus + 1).to_string();
    let all = cpus.to_string();
    let not_int = |key: &str, text: &str, lo: &str, hi: &str| Refusal {
        key: "not-whole-number-in-range",
        values: [key, text, lo, hi].map(String::from).to_vec(),
    };
    let nccl_ifname_bad = |value: &str| Refusal {
        key: "nccl-ifname-bad",
        values: vec![value.to_string()],
    };
    let refused: Vec<(Vec<&str>, Refusal)> = vec![
        // 13.2: a negative `--models-max` clears the key (s13_2a), so it is no
        // refusal any more; the ModelsMax range is pinned by the file checks.
        (
            vec!["--log-verbosity", "7"],
            not_int("LogVerbosity", "7", "0", "5"),
        ),
        (
            vec!["--threads", &over],
            not_int("Threads", &over, "1", &all),
        ),
        // Brief 47 (NS.14): one interface name, refused with nothing written.
        (vec!["--nccl-socket-ifname", "^lo"], nccl_ifname_bad("^lo")),
        (
            vec!["--nccl-socket-ifname", "lo,eth0"],
            nccl_ifname_bad("lo,eth0"),
        ),
        (
            vec!["--nccl-socket-ifname", "abcdefghijklmnop"],
            nccl_ifname_bad("abcdefghijklmnop"),
        ),
        (
            vec!["--threads-batch", &over],
            not_int("ThreadsBatch", &over, "1", &all),
        ),
    ];
    // The address: a key of the instance's record since IP7e, so under the
    // manager `server set` refuses it outright (pinned by
    // `ip7e_server_set_the_address_flags_under_the_manager_name_instance_address`)
    // and these checks of the profile are reached only where the CLI owns the
    // file (macOS).
    let address_refused: Vec<(Vec<&str>, Refusal)> = vec![
        (vec!["--port", "0"], not_int("Port", "0", "1", "65535")),
        (
            vec!["--hostname", "0.0.0.0,127.0.0.1"],
            Refusal {
                key: "bind-all-with-others",
                values: vec![],
            },
        ),
    ];
    let urls = [
        ("http://h:1/v1/", "http://h:1"),
        ("http://h:1/v1", "http://h:1"),
        ("http://h:1/v1//", "http://h:1"),
        ("http://h:1/", "http://h:1"),
        ("https://gw.example.com/llm", "https://gw.example.com/llm"),
    ];
    let seed = "[Server]\nPort = 8080\n";

    // ── The manager backend: refused before the manager is asked ─────────
    let log = fake::log();
    for (flags, want) in &refused {
        let c =
            FakeClient::new(&log, InstanceState::Inactive).with_file("server@default.ini", seed);
        let files = c.files.clone();
        let args: Vec<&str> = ["x", "server", "set"]
            .iter()
            .copied()
            .chain(flags.iter().copied())
            .collect();
        let cli = parse(&args);
        log.lock().unwrap().clear();
        match fake::scoped(fake::backend(c), || run(cli)) {
            Ok(()) => panic!("manager {flags:?}: written"),
            Err(err) => assert!(
                format!("{err:#}").contains(&want.text()),
                "manager {flags:?}: {err:#} does not carry {:?}",
                want.text()
            ),
        }
        assert!(
            fake::writes(&log).is_empty(),
            "manager {flags:?}: {:?}",
            fake::writes(&log)
        );
        assert_eq!(
            files
                .lock()
                .unwrap()
                .get("server@default.ini")
                .map(String::as_str),
            Some(seed),
            "manager {flags:?}: the file changed"
        );
    }
    for (typed, stored) in urls {
        let c =
            FakeClient::new(&log, InstanceState::Inactive).with_file("server@default.ini", seed);
        let files = c.files.clone();
        let cli = parse(&["x", "server", "set", "--opencode-base-url", typed]);
        fake::scoped(fake::backend(c), || run(cli)).expect("server set");
        let text = files
            .lock()
            .unwrap()
            .get("server@default.ini")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            crate::server_cfg::from_text(&text)
                .opencode_base_url
                .as_deref(),
            Some(stored),
            "manager {typed:?}"
        );
    }
    // The CPU count itself is a thread count the sliders reach.
    let c = FakeClient::new(&log, InstanceState::Inactive).with_file("server@default.ini", seed);
    let files = c.files.clone();
    let cli = parse(&[
        "x",
        "server",
        "set",
        "--threads",
        &all,
        "--threads-batch",
        &all,
    ]);
    fake::scoped(fake::backend(c), || run(cli)).expect("server set --threads <cpus>");
    let text = files
        .lock()
        .unwrap()
        .get("server@default.ini")
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        crate::server_cfg::from_text(&text).threads,
        Some(cpus as i32)
    );

    // ── The direct backend (macOS): the per-user server.ini ─────────────
    let ini = crate::paths::server_ini();
    std::fs::create_dir_all(ini.parent().expect("a parent")).expect("config dir");
    for (flags, want) in refused.iter().chain(address_refused.iter()) {
        std::fs::write(&ini, seed).expect("seed server.ini");
        let args: Vec<&str> = ["x", "server", "set"]
            .iter()
            .copied()
            .chain(flags.iter().copied())
            .collect();
        let cli = parse(&args);
        match fake::scoped(Backend::Direct, || run(cli)) {
            Ok(()) => panic!("direct {flags:?}: written"),
            Err(err) => assert!(
                format!("{err:#}").contains(&want.text()),
                "direct {flags:?}: {err:#} does not carry {:?}",
                want.text()
            ),
        }
        assert_eq!(
            std::fs::read_to_string(&ini).ok().as_deref(),
            Some(seed),
            "direct {flags:?}: server.ini changed"
        );
    }
    for (typed, stored) in urls {
        std::fs::write(&ini, seed).expect("seed server.ini");
        let cli = parse(&["x", "server", "set", "--opencode-base-url", typed]);
        fake::scoped(Backend::Direct, || run(cli)).expect("server set");
        assert_eq!(
            crate::server_cfg::load_from(&ini)
                .opencode_base_url
                .as_deref(),
            Some(stored),
            "direct {typed:?}"
        );
    }
}

/// E2E phase (an isolated test of `src/tests/mod.rs`):
/// `config import` hands the per-user files to the manager through the seam,
/// leaves them in place, fails with the refusal's text (which `main` prints
/// on stderr before exiting non-zero) after keeping what was written, and
/// succeeds with nothing to do when there is nothing to import.
#[cfg(test)]
pub(crate) fn cli_import_e2e() {
    use crate::server_control::fake::{self, FakeClient};
    use clap::Parser;
    use pai_core::client::{ClientError, InstanceState};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let user = crate::paths::config_dir();
    let import = || run(Cli::try_parse_from(["x", "config", "import"]).expect("parses"));
    const SERVER: &str = "[Server]\r\nPort = 8080\r\nModelsMax = 6\r\n";
    const MODELS: &str = "[Qwen3.8-27B]\r\nmodel = /mnt/data/models/Qwen3.8-27B-Q8_0.gguf\r\n";

    // Nothing per user: nothing to import, success, even with no manager.
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_read = Some(ClientError::Unavailable);
    c.fail_write = Some(ClientError::Unavailable);
    fake::scoped(fake::backend(c), import).expect("nothing to import is a success");
    assert_eq!(fake::writes(&log), Vec::<String>::new());

    std::fs::create_dir_all(&user).expect("config dir");
    std::fs::write(user.join("server.ini"), SERVER).expect("server.ini");
    // The model profiles file of an earlier install, under the name that install
    // wrote it under: the hand-over reads that name, never the manager's.
    std::fs::write(user.join("presets.ini"), MODELS).expect("presets.ini");

    // No manager, with files to import: the client's text, nothing written.
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_read = Some(ClientError::Unavailable);
    c.fail_write = Some(ClientError::Unavailable);
    match fake::scoped(fake::backend(c), import) {
        Ok(()) => panic!("no manager: succeeded"),
        Err(err) => assert!(
            format!("{err:#}").contains(&ClientError::Unavailable.text()),
            "{err:#}"
        ),
    }

    // models.ini refused: fails with the refusal's text; the server file
    // written before it stays.
    let refusal = pai_core::checks::Refusal {
        key: "load-on-startup-over-max",
        values: ["7", "6"].map(String::from).to_vec(),
    };
    let e = ClientError::Invalid(refusal);
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.fail_write_of.insert("models.ini".into(), e.clone());
    let files = c.files.clone();
    match fake::scoped(fake::backend(c), import) {
        Ok(()) => panic!("refused: succeeded"),
        Err(err) => assert!(format!("{err:#}").contains(&e.text()), "{err:#}"),
    }
    assert_eq!(
        fake::writes(&log),
        ["write_file server@default.ini", "write_file models.ini"]
    );
    assert_eq!(
        files
            .lock()
            .unwrap()
            .get("server@default.ini")
            .map(String::as_str),
        Some(SERVER)
    );

    // Again: only what is left, a success.
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.files = files.clone();
    fake::scoped(fake::backend(c), import).expect("the rest imported");
    assert_eq!(fake::writes(&log), ["write_file models.ini"]);
    assert_eq!(
        files.lock().unwrap().get("models.ini").map(String::as_str),
        Some(MODELS)
    );

    // Once more: nothing to import, a success, nothing written.
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive);
    c.files = files.clone();
    fake::scoped(fake::backend(c), import).expect("nothing left is a success");
    assert_eq!(fake::writes(&log), Vec::<String>::new());

    // The user's files are where they were, byte for byte.
    assert_eq!(
        std::fs::read_to_string(user.join("server.ini")).unwrap(),
        SERVER
    );
    assert_eq!(
        std::fs::read_to_string(user.join("presets.ini")).unwrap(),
        MODELS
    );
}

/// E2E phase (an isolated test of `src/tests/mod.rs`): the server
/// file `pai server …` reads and writes is the profile the manager's record
/// names, never `server@<id>.ini`, and a record that cannot be read fails the
/// command with its own text and no server file read (`ARCHITECTURE.md`,
/// slice 13).
#[cfg(test)]
pub(crate) fn cli_server_profile_e2e() {
    use crate::server_control::fake::{self, FakeClient};
    use clap::Parser;
    use pai_core::client::{ClientError, InstanceState};
    let dir = tempfile::tempdir().expect("tempdir");
    crate::paths::redirect_for_tests(dir.path());
    let user = crate::paths::config_dir();
    let cli = |args: &[&str]| Cli::try_parse_from(args).expect("parses");
    /// The file reads the fake was asked for, in order.
    fn reads(log: &fake::Log) -> Vec<String> {
        log.lock()
            .unwrap()
            .iter()
            .filter(|e| e.starts_with("read_file "))
            .cloned()
            .collect()
    }
    const SEED: &str = "[Server]\nPort = 8080\n";

    // The record's row for `default` names the profile `big`: the read and the
    // write are `server@big.ini`, and the file of the id is left as it was.
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "big", 0)
        .with_file("server@big.ini", SEED)
        .with_file("server@default.ini", "[Server]\nPort = 7777\n");
    let files = c.files.clone();
    fake::scoped(fake::backend(c), || {
        log.lock().unwrap().clear();
        run(cli(&["x", "server", "set", "--log-verbosity", "3"])).expect("server set");
        assert_eq!(
            // The save reads the model profile pool to check the startup count,
            // so its read sits between the file read and the write.
            reads(&log),
            ["read_file server@big.ini", "read_file models.ini"],
            "the read is the profile's file: {log:?}"
        );
        assert_eq!(
            fake::writes(&log),
            ["write_file server@big.ini"],
            "the write names the profile's file"
        );
        let big = files
            .lock()
            .unwrap()
            .get("server@big.ini")
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            crate::server_cfg::from_text(&big).log_verbosity,
            Some(3),
            "{big}"
        );
        assert_eq!(
            crate::server_cfg::from_text(
                &files
                    .lock()
                    .unwrap()
                    .get("server@default.ini")
                    .cloned()
                    .unwrap_or_default()
            )
            .port,
            Some(7777),
            "server@default.ini is not touched"
        );
    });

    // `server show` reads the same file: the port it prints is the profile's.
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive)
        .with_instance("default", "big", 0)
        .with_file("server@big.ini", "[Server]\nPort = 9011\n");
    fake::scoped(fake::backend(c), || {
        log.lock().unwrap().clear();
        run(cli(&["x", "server", "show"])).expect("server show");
        assert_eq!(
            reads(&log),
            ["read_file server@big.ini"],
            "the read is the profile's file: {log:?}"
        );
    });

    // The record that cannot be read fails the command with the manager's own
    // text, and the command stops there (IP7a: a read that cannot be answered
    // is an error, never the defaults), so the save never runs. Nothing is
    // read at all: not a server file (the record is what names it), and not
    // even the save's own read of the model profile pool
    // (`server_cfg::save` checks the startup count before it writes).
    let log = fake::log();
    let mut c = FakeClient::new(&log, InstanceState::Inactive)
        .with_file("server@default.ini", SEED)
        .with_file("models.ini", "");
    c.fail_instances = Some(ClientError::Unavailable);
    let files = c.files.clone();
    let before = files.lock().unwrap().clone();
    match fake::scoped(fake::backend(c), || {
        run(cli(&["x", "server", "set", "--log-verbosity", "3"]))
    }) {
        Ok(()) => panic!("a record that cannot be read: succeeded"),
        Err(err) => assert!(
            format!("{err:#}").contains(&ClientError::Unavailable.text()),
            "{err:#} carries the manager's news"
        ),
    }
    assert!(
        reads(&log).is_empty(),
        "the refused record read stops the command before the save: nothing read at all: {log:?}"
    );
    assert!(fake::writes(&log).is_empty(), "nothing written");
    assert_eq!(*files.lock().unwrap(), before, "the files as they were");

    // A row whose section names no profile is no instance: the command fails,
    // and nothing is read at all (IP7a): the record names no file to read, so
    // `server_cfg::load` fails and the save, with its read of the model
    // profile pool, is never reached.
    let log = fake::log();
    let mut c =
        FakeClient::new(&log, InstanceState::Inactive).with_file("server@default.ini", SEED);
    c.instances = vec![pai_core::client::InstanceInfo {
        urls: Vec::new(),
        bind: String::new(),
        dynamic_port: false,
        id: "default".into(),
        engine: "llama.cpp".into(),
        server_profile: None,
        port: 0,
        profile_tags: vec![],
        instance_tags: vec![],
        label: None,
        converged: true,
        reason: None,
        pending_restart: false,
        instance_profile: None,
        hostname: None,
        display: String::new(),
        ..Default::default()
    }];
    let _files = c.files.clone();
    match fake::scoped(fake::backend(c), || {
        run(cli(&["x", "server", "set", "--log-verbosity", "3"]))
    }) {
        Ok(()) => panic!("a section naming no profile: succeeded"),
        Err(err) => assert!(
            format!("{err:#}").contains(&ClientError::NoInstance.text()),
            "{err:#} names no instance"
        ),
    }
    assert!(
        reads(&log).is_empty(),
        "the row naming no profile stops the command before the save: nothing read at all: {log:?}"
    );
    assert!(fake::writes(&log).is_empty(), "nothing written");

    // The hand-over of the per-user server file goes to the profile's name, so
    // the next `server show` reads what the import wrote.
    std::fs::create_dir_all(&user).expect("config dir");
    std::fs::write(user.join("server.ini"), "[Server]\r\nPort = 8080\r\n").expect("server.ini");
    let log = fake::log();
    let c = FakeClient::new(&log, InstanceState::Inactive).with_instance("default", "big", 0);
    let files = c.files.clone();
    fake::scoped(fake::backend(c), || {
        run(cli(&["x", "config", "import"])).expect("import");
        assert_eq!(
            fake::writes(&log),
            ["write_file server@big.ini"],
            "the import writes the profile's file"
        );
        assert!(
            files.lock().unwrap().contains_key("server@big.ini"),
            "the profile's file: {:?}",
            files.lock().unwrap().keys().clone().collect::<Vec<_>>()
        );
    });
}
