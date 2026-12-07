//! Subcomandos de linha de comando (rodam sem abrir janela):
//!
//! ```text
//! aic add "pagar o boleto @sexta"               # nova tarefa
//! aic tasks [--all] [--json]                    # lista tarefas
//! aic done <id>                                 # conclui (prefixo do id serve)
//! aic sub <id> ["título"] | done|undo|rm <id> <n> # subtarefas (n começa em 1)
//! aic ws ls|new|go …                            # workspaces (new/go pedem ao app aberto)
//! aic session [--repo r] [--ws w] [-- prompt]   # abre um Claude/shell no app aberto
//! aic sessions | repos                          # o que está aberto / repos conhecidos
//! aic anakin [--send] "texto" | voz | show       # fala com o Anakin (assistente)
//! aic usage [--days N] [--config-dir D]… [--json] # consumo de tokens do Claude Code
//! aic hook                                      # (hooks do Claude) grava evento
//! aic statusline                                # (statusLine do Claude) grava o snapshot, sem imprimir
//! aic export-icon <dir>                         # PNGs do ícone (16..512) em <dir>
//! ```

use std::io::Read;

use aic_core::claude::StatusSnapshot;
use aic_core::events::{self, HookEvent};
use aic_core::inbox::{self, Command as Cmd};
use aic_core::quickadd;
use aic_core::{Config, Store, Task, paths};
use anyhow::{Result, bail};
use chrono::Local;

pub enum Cli {
    Gui { fresh: bool },
    Run(Box<dyn FnOnce() -> Result<()>>),
}

pub fn parse(args: Vec<String>) -> Cli {
    let mut it = args.into_iter().skip(1);
    let first = it.next();
    match first.as_deref() {
        Some("add" | "a" | "t") => {
            let rest: Vec<String> = it.collect();
            Cli::Run(Box::new(move || add(&rest.join(" "))))
        }
        Some("tasks" | "ls") => {
            let rest: Vec<String> = it.collect();
            Cli::Run(Box::new(move || {
                tasks(
                    rest.iter().any(|a| a == "--all"),
                    rest.iter().any(|a| a == "--json"),
                )
            }))
        }
        Some("done") => {
            let id = it.next().unwrap_or_default();
            Cli::Run(Box::new(move || done(&id)))
        }
        Some("sub" | "subs" | "subtarefa") => {
            let rest: Vec<String> = it.collect();
            Cli::Run(Box::new(move || sub(rest)))
        }
        Some("ws" | "workspace" | "workspaces") => {
            let rest: Vec<String> = it.collect();
            Cli::Run(Box::new(move || workspace(rest)))
        }
        Some("session" | "sessao" | "sessão" | "s") => {
            let rest: Vec<String> = it.collect();
            Cli::Run(Box::new(move || session(rest)))
        }
        Some("sessions" | "sessoes" | "sessões") => {
            let json = it.any(|a| a == "--json");
            Cli::Run(Box::new(move || sessions(json)))
        }
        Some("repos") => Cli::Run(Box::new(repos)),
        Some("usage" | "uso" | "consumo") => {
            let rest: Vec<String> = it.collect();
            Cli::Run(Box::new(move || usage(rest)))
        }
        Some("anakin") => {
            let rest: Vec<String> = it.collect();
            Cli::Run(Box::new(move || anakin(rest)))
        }
        Some("voz" | "voice") => Cli::Run(Box::new(|| ask(Cmd::Voice, 5).map(|_| ()))),
        Some("hook") => Cli::Run(Box::new(hook)),
        Some("statusline") => Cli::Run(Box::new(statusline)),
        Some("export-icon") => {
            let dir = it.next().unwrap_or_default();
            Cli::Run(Box::new(move || export_icon(&dir)))
        }
        Some("--version" | "-V" | "version") => Cli::Run(Box::new(|| {
            println!("aic {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        })),
        Some("--help" | "-h" | "help") => Cli::Run(Box::new(|| {
            println!("{}", HELP);
            Ok(())
        })),
        _ => {
            let mut fresh = false;
            let mut all: Vec<String> = first.into_iter().collect();
            all.extend(it);
            for a in &all {
                if a == "--fresh" {
                    fresh = true;
                }
            }
            Cli::Gui { fresh }
        }
    }
}

const HELP: &str = "aic (Anakin) — central de vibecode pessoal

Uso:
  aic [--fresh]                                          abre o app
  aic add \"texto @amanhã\"                                cria tarefa (a data é opcional)
  aic tasks [--all] [--json]                             lista tarefas
  aic done <id>                                          conclui tarefa
  aic sub <id>                                           lista as subtarefas (numeradas a partir de 1)
  aic sub <id> \"título\"                                 cria subtarefa
  aic sub done|undo|rm <id> <n>                          conclui / reabre / apaga a subtarefa n
  aic ws ls [--json]                                     lista workspaces
  aic ws new <nome> [--go]                               cria workspace (--go: vai pra ele)
  aic ws go <nome>                                       vai pro workspace
  aic session [--ws W] [--repo R | --cwd P] [--branch B] [--name N] [--shell] [-- prompt]
                                                         abre um Claude (ou shell) numa sessão nova
  aic sessions [--json]                                  terminais abertos, por workspace
  aic repos                                              repos das pastas de projetos
  aic anakin [--send] \"texto\"                             escreve pro Anakin (assistente)
  aic anakin show | aic voz                               mostra o Anakin / liga-desliga a gravação
  aic usage [--days N] [--config-dir DIR]... [--json]
                                                         consumo de tokens do Claude Code e custo
                                                         equivalente em API (padrão: 7 dias, ~/.claude;
                                                         --config-dir repetido = várias contas)
  aic export-icon <dir>                                  gera <dir>/aic-<N>.png (16..512)
  aic hook | statusline                                  (usados pelo Claude Code)";

/// Tira `--flag valor` (ou `--flag=valor`) de `args`.
fn take_opt(args: &mut Vec<String>, names: &[&str]) -> Option<String> {
    let i = args.iter().position(|a| {
        names.contains(&a.as_str()) || names.iter().any(|n| a.starts_with(&format!("{n}=")))
    })?;
    let a = args.remove(i);
    match a.split_once('=') {
        Some((_, v)) if a.starts_with("--") => Some(v.to_string()),
        _ => (i < args.len()).then(|| args.remove(i)),
    }
}

/// Tira `--flag` (sem valor) de `args`.
fn take_flag(args: &mut Vec<String>, names: &[&str]) -> bool {
    let before = args.len();
    args.retain(|a| !names.contains(&a.as_str()));
    args.len() != before
}

/// Manda um comando pro app aberto e espera a resposta (até `secs`).
fn ask(cmd: Cmd, secs: u64) -> Result<String> {
    if !inbox::app_running() {
        bail!("o AIC não está aberto (abra com `aic`)");
    }
    let id = inbox::send(cmd)?;
    match inbox::wait_reply(&id, std::time::Duration::from_secs(secs)) {
        Some(r) if r.ok => {
            println!("✓ {}", r.message);
            Ok(r.message)
        }
        Some(r) => bail!("{}", r.message),
        None => {
            bail!("o AIC não respondeu em {secs}s (o pedido fica na fila e roda quando ele puder)")
        }
    }
}

fn workspace(mut args: Vec<String>) -> Result<()> {
    let sub = if args.is_empty() {
        "ls".to_string()
    } else {
        args.remove(0)
    };
    match sub.as_str() {
        "ls" | "list" => {
            let store = store()?;
            let wss = store.workspaces()?;
            let sessions = store.sessions()?;
            if args.iter().any(|a| a == "--json") {
                let v: Vec<serde_json::Value> = wss
                    .iter()
                    .map(|w| {
                        serde_json::json!({
                            "id": w.id,
                            "name": w.name,
                            "sessions": sessions.iter().filter(|s| s.workspace == w.id).count(),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&v)?);
                return Ok(());
            }
            if wss.is_empty() {
                println!("nenhum workspace salvo ainda (o app cria o \"Principal\" ao abrir)");
            }
            for (i, w) in wss.iter().enumerate() {
                let s = sessions.iter().filter(|s| s.workspace == w.id).count();
                println!("{}  {:<24} {s} terminais", i + 1, w.name);
            }
            Ok(())
        }
        "new" | "novo" | "add" => {
            let switch = take_flag(&mut args, &["--go", "-g"]);
            let name = args.join(" ");
            if name.trim().is_empty() {
                bail!("uso: aic ws new <nome> [--go]");
            }
            ask(Cmd::NewWorkspace { name, switch }, 10).map(|_| ())
        }
        "go" | "ir" => {
            let name = args.join(" ");
            if name.trim().is_empty() {
                bail!("uso: aic ws go <nome>");
            }
            ask(Cmd::GotoWorkspace { name }, 10).map(|_| ())
        }
        other => bail!("subcomando desconhecido: ws {other} (ls, new, go)"),
    }
}

fn session(mut args: Vec<String>) -> Result<()> {
    // tudo depois de `--` é a primeira mensagem pro Claude
    let prompt = args.iter().position(|a| a == "--").map(|i| {
        args.split_off(i)
            .into_iter()
            .skip(1)
            .collect::<Vec<_>>()
            .join(" ")
    });
    let workspace = take_opt(&mut args, &["--ws", "--workspace", "-w"]);
    let repo = take_opt(&mut args, &["--repo", "-r"]);
    let cwd = take_opt(&mut args, &["--cwd", "--dir", "-C"]).map(|p| {
        let p = p
            .strip_prefix("~/")
            .map(|r| paths::home_dir().join(r))
            .unwrap_or_else(|| p.into());
        std::path::absolute(&p).unwrap_or(p)
    });
    let branch = take_opt(&mut args, &["--branch", "-b"]);
    let name = take_opt(&mut args, &["--name", "--nome", "-n"]);
    let shell = take_flag(&mut args, &["--shell"]);
    if let Some(extra) = args.first() {
        bail!("argumento desconhecido: {extra} (veja `aic help`)");
    }
    ask(
        Cmd::NewSession {
            workspace,
            name,
            repo,
            cwd,
            shell,
            branch,
            prompt: prompt.filter(|p| !p.trim().is_empty()),
        },
        20,
    )
    .map(|_| ())
}

fn sessions(json: bool) -> Result<()> {
    let store = store()?;
    let wss = store.workspaces()?;
    let list = store.sessions()?;
    if json {
        let v: Vec<serde_json::Value> = list
            .iter()
            .map(|s| {
                serde_json::json!({
                    "id": s.id, "name": s.name, "kind": s.kind, "cwd": s.cwd, "repo": s.repo,
                    "workspace": wss.iter().find(|w| w.id == s.workspace).map(|w| w.name.clone()),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    for w in &wss {
        let mine: Vec<_> = list.iter().filter(|s| s.workspace == w.id).collect();
        println!("{} ({})", w.name, mine.len());
        for s in mine {
            let kind = match &s.kind {
                aic_core::SessionKind::Claude => "claude",
                aic_core::SessionKind::Shell => "shell",
                aic_core::SessionKind::Command(_) => "cmd",
            };
            println!(
                "  {}  {:<6} {:<28} {}",
                &s.id.to_string()[..8],
                kind,
                s.name,
                paths::pretty(&s.cwd)
            );
        }
    }
    if !inbox::app_running() {
        println!("(o AIC está fechado: esta é a lista salva da última vez)");
    }
    Ok(())
}

fn repos() -> Result<()> {
    for (name, path) in Config::load().repo_paths() {
        println!("{name:<32} {}", paths::pretty(&path));
    }
    Ok(())
}

fn anakin(mut args: Vec<String>) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("show" | "mostrar") => ask(Cmd::Show, 5).map(|_| ()),
        Some("voz" | "voice") => ask(Cmd::Voice, 5).map(|_| ()),
        _ => {
            let send = take_flag(&mut args, &["--send", "-s"]);
            let text = args.join(" ");
            if text.trim().is_empty() {
                return ask(Cmd::Show, 5).map(|_| ());
            }
            ask(Cmd::Say { text, send }, 5).map(|_| ())
        }
    }
}

fn store() -> Result<Store> {
    paths::ensure_dirs()?;
    Store::open(&paths::db_path())
}

fn add(text: &str) -> Result<()> {
    if text.trim().is_empty() {
        bail!("uso: aic add \"texto da tarefa @data\"");
    }
    let store = store()?;
    let parsed = quickadd::parse(text, Local::now().date_naive());
    if parsed.title.trim().is_empty() {
        bail!("a tarefa precisa de um título além da data");
    }
    let mut task = Task::new(parsed.title);
    task.due = parsed.due;
    task.tags = parsed.tags;
    store.save_task(&task)?;
    let short = &task.id.to_string()[..8];
    match task.due {
        Some(d) => println!(
            "✓ tarefa criada [{short}]: {}  ({})",
            task.title,
            quickadd::due_label(d, Local::now().date_naive())
        ),
        None => println!("✓ tarefa criada [{short}]: {}", task.title),
    }
    Ok(())
}

fn tasks(all: bool, json: bool) -> Result<()> {
    let store = store()?;
    let mut list = store.tasks()?;
    list.retain(|t| all || !t.done);
    // com data primeiro, a mais próxima em cima
    list.sort_by_key(|t| (t.done, t.due.is_none(), t.due, t.created_at));
    if json {
        println!("{}", serde_json::to_string_pretty(&list)?);
        return Ok(());
    }
    if list.is_empty() {
        println!("nenhuma tarefa aberta. crie uma com: aic add \"...\"");
    }
    let today = Local::now().date_naive();
    for t in list {
        let due = t
            .due
            .map(|d| quickadd::due_label(d, today))
            .unwrap_or_default();
        let tags: String = t.tags.iter().map(|g| format!("  #{g}")).collect();
        let subs = match t.subtask_progress() {
            (_, 0) => String::new(),
            (d, n) => format!("  [{d}/{n}]"),
        };
        let notes = if t.notes.trim().is_empty() {
            String::new()
        } else {
            format!("  — {}", t.notes.trim().replace('\n', " "))
        };
        println!(
            "{}  {} {:<12} {}{subs}{tags}{notes}",
            &t.id.to_string()[..8],
            if t.done { "✓" } else { " " },
            due,
            t.title,
        );
        print_subtasks(&t, &" ".repeat(25));
    }
    Ok(())
}

/// A tarefa cujo id começa com `prefix` (4+ caracteres, sem ambiguidade).
fn find_task(store: &Store, prefix: &str) -> Result<Task> {
    if prefix.len() < 4 {
        bail!("passe pelo menos 4 caracteres do id (veja `aic tasks`)");
    }
    let mut matches: Vec<Task> = store
        .tasks()?
        .into_iter()
        .filter(|t| t.id.to_string().starts_with(prefix))
        .collect();
    match matches.len() {
        1 => Ok(matches.remove(0)),
        0 => bail!("nenhuma tarefa com id {prefix}…"),
        _ => bail!("mais de uma tarefa com id {prefix}…; use mais caracteres"),
    }
}

fn done(prefix: &str) -> Result<()> {
    let store = store()?;
    let mut t = find_task(&store, prefix)?;
    t.done = true;
    t.touch();
    store.save_task(&t)?;
    println!("✓ concluída: {}", t.title);
    Ok(())
}

/// `[x] 1. título` por subtarefa, com o indent pedido.
fn print_subtasks(t: &Task, indent: &str) {
    for (i, s) in t.subtasks.iter().enumerate() {
        println!(
            "{indent}[{}] {}. {}",
            if s.done { "x" } else { " " },
            i + 1,
            s.title
        );
    }
}

/// `aic sub <id> ["título"]` e `aic sub done|undo|rm <id> <n>`.
fn sub(args: Vec<String>) -> Result<()> {
    const USO: &str =
        "uso: aic sub <id> [\"título\"]  |  aic sub done|undo|rm <id> <n>  (n começa em 1)";
    let store = store()?;
    let (action, rest) = match args.first().map(String::as_str) {
        Some(a @ ("done" | "undo" | "rm")) => (Some(a), &args[1..]),
        Some(_) => (None, &args[..]),
        None => bail!(USO),
    };
    let Some(prefix) = rest.first() else {
        bail!(USO);
    };
    let mut t = find_task(&store, prefix)?;
    let short = &t.id.to_string()[..8];
    let Some(action) = action else {
        let title = rest[1..].join(" ");
        if title.trim().is_empty() {
            let (d, n) = t.subtask_progress();
            println!("[{short}] {}  ({d}/{n})", t.title);
            print_subtasks(&t, "  ");
            return Ok(());
        }
        let i = t.add_subtask(&title).unwrap_or_default();
        t.touch();
        store.save_task(&t)?;
        let (d, n) = t.subtask_progress();
        println!("✓ subtarefa {} em [{short}] {}  ({d}/{n})", i + 1, t.title);
        return Ok(());
    };
    let n: usize = rest
        .get(1)
        .and_then(|n| n.parse().ok())
        .filter(|n| *n >= 1)
        .ok_or_else(|| anyhow::anyhow!(USO))?;
    let Some(s) = t.subtasks.get_mut(n - 1) else {
        bail!(
            "[{short}] tem {} subtarefa(s); não existe a {n}",
            t.subtasks.len()
        );
    };
    let title = s.title.clone();
    let msg = match action {
        "done" => {
            s.done = true;
            "concluída"
        }
        "undo" => {
            s.done = false;
            "reaberta"
        }
        _ => {
            t.subtasks.remove(n - 1);
            "apagada"
        }
    };
    t.touch();
    store.save_task(&t)?;
    let (d, total) = t.subtask_progress();
    println!("✓ subtarefa {msg}: {title}  ({d}/{total})");
    Ok(())
}

/// `~/x` → `$HOME/x`.
fn expand_home(p: &str) -> std::path::PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => paths::home_dir().join(rest),
        None if p == "~" => paths::home_dir(),
        None => p.into(),
    }
}

/// `$HOME/x` → `~/x`, pra caber na tela.
fn tilde(p: &str) -> String {
    let home = paths::home_dir().to_string_lossy().into_owned();
    match p.strip_prefix(&home) {
        Some(rest) if !home.is_empty() => format!("~{rest}"),
        _ => p.to_string(),
    }
}

/// `1234567` → `1,2 M`; `45000` → `45 k`.
fn human(n: u64) -> String {
    let f = n as f64;
    let s = if f >= 1e9 {
        format!("{:.1} B", f / 1e9)
    } else if f >= 1e6 {
        format!("{:.1} M", f / 1e6)
    } else if f >= 1e3 {
        format!("{:.0} k", f / 1e3)
    } else {
        n.to_string()
    };
    s.replace('.', ",")
}

/// Corta pela esquerda pra caber em `n` caracteres: `…/repos/hermes`.
fn fit(s: &str, n: usize) -> String {
    let len = s.chars().count();
    if len <= n {
        return s.to_string();
    }
    let tail: String = s.chars().skip(len - (n - 1)).collect();
    format!("…{tail}")
}

/// `16.25` → `16,3%`.
fn pct(v: f64) -> String {
    format!("{v:.1}%").replace('.', ",")
}

/// `1234.5` → `US$ 1.234,50`.
fn usd(v: f64) -> String {
    let cents = (v * 100.0).round() as i64;
    let int = (cents / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(c);
    }
    format!("US$ {grouped},{:02}", cents % 100)
}

fn print_summary(s: &aic_core::usage::Summary) {
    use aic_core::usage::model_label;
    let t = &s.tokens;
    println!(
        "  {} chamadas · {} sessões · {} em custo equivalente de API",
        s.calls,
        s.sessions,
        usd(s.cost)
    );
    println!(
        "  tokens: entrada {} · cache write {} · cache read {} · saída {}",
        human(t.input),
        human(t.cache_write),
        human(t.cache_read),
        human(t.output)
    );
    println!(
        "  contexto por chamada: p50 {} · p90 {}",
        human(s.ctx_p50),
        human(s.ctx_p90)
    );
    println!(
        "  {}: {} das chamadas · {} do custo",
        model_label(aic_core::usage::WATCH_MODEL),
        pct(s.watch_calls_pct),
        pct(s.watch_cost_pct)
    );
    if s.calls == 0 {
        return;
    }
    println!(
        "\n  {:<16} {:>9} {:>9} {:>9} {:>9} {:>9} {:>14}",
        "modelo", "chamadas", "entrada", "c.write", "c.read", "saída", "custo"
    );
    for m in &s.models {
        println!(
            "  {:<16} {:>9} {:>9} {:>9} {:>9} {:>9} {:>14}",
            m.detail,
            m.calls,
            human(m.tokens.input),
            human(m.tokens.cache_write),
            human(m.tokens.cache_read),
            human(m.tokens.output),
            usd(m.cost)
        );
    }
    println!("\n  top 5 sessões");
    for x in &s.top_sessions {
        println!(
            "  {:<8}  {:<36} {:>6} cham. {:>9} ctx {:>14}",
            x.key.chars().take(8).collect::<String>(),
            fit(&tilde(&x.detail), 36),
            x.calls,
            human(x.tokens.input + x.tokens.cache_write + x.tokens.cache_read),
            usd(x.cost)
        );
    }
    println!("\n  top projetos");
    for p in s.projects.iter().take(8) {
        println!(
            "  {:<46} {:>3} sess. {:>6} cham. {:>14}",
            fit(&tilde(&p.key), 46),
            p.sessions,
            p.calls,
            usd(p.cost)
        );
    }
    if !s.unpriced.is_empty() {
        let list: Vec<String> = s
            .unpriced
            .iter()
            .map(|(m, t)| format!("{m} ({})", human(*t)))
            .collect();
        println!("\n  sem preço (fora do custo): {}", list.join(", "));
    }
}

/// `aic usage [--days N] [--config-dir D]... [--json]`: consumo de tokens dos transcripts
/// (`<config>/projects/**/*.jsonl`), por conta e somado.
fn usage(mut args: Vec<String>) -> Result<()> {
    use aic_core::usage::{Aggregator, PriceTable, summarize};
    let json = take_flag(&mut args, &["--json"]);
    let days: i64 = match take_opt(&mut args, &["--days", "-d"]) {
        Some(d) => d
            .parse()
            .ok()
            .filter(|d| *d >= 1)
            .ok_or_else(|| anyhow::anyhow!("--days precisa ser um número ≥ 1"))?,
        None => 7,
    };
    let mut dirs = Vec::new();
    while let Some(d) = take_opt(&mut args, &["--config-dir", "-c"]) {
        dirs.push(expand_home(&d));
    }
    if let Some(extra) = args.first() {
        bail!("argumento desconhecido: {extra} (veja aic help)");
    }
    if dirs.is_empty() {
        dirs.push(paths::claude_dir());
    }
    dirs.dedup();
    let today = Local::now().date_naive();
    let prices = PriceTable::load();
    let mut accounts = Vec::new();
    for dir in &dirs {
        let projects = dir.join("projects");
        if !projects.is_dir() {
            bail!(
                "não achei {} (é a pasta de config do Claude?)",
                projects.display()
            );
        }
        let mut ag = Aggregator::with_root(projects, prices.clone()).with_days(days);
        ag.scan();
        accounts.push((
            tilde(&dir.to_string_lossy()),
            ag.report(today),
            ag.contexts(today),
        ));
    }
    let per: Vec<_> = accounts
        .iter()
        .map(|(label, r, c)| summarize(label, &[r], c, days))
        .collect();
    let all_ctx: Vec<u64> = accounts.iter().flat_map(|a| a.2.iter().copied()).collect();
    let reports: Vec<_> = accounts.iter().map(|a| &a.1).collect();
    let total = summarize("todas", &reports, &all_ctx, days);
    if json {
        let v = serde_json::json!({ "accounts": per, "total": total });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    let span = if days == 1 {
        "1 dia".to_string()
    } else {
        format!("{days} dias")
    };
    let period = format!(
        "{} a {}",
        total.since.format("%d/%m"),
        total.until.format("%d/%m")
    );
    if per.len() == 1 {
        println!(
            "Consumo do Claude Code · {span} ({period}) · {}",
            per[0].label
        );
        print_summary(&per[0]);
        return Ok(());
    }
    println!(
        "Consumo do Claude Code · {span} ({period}) · {} contas somadas",
        per.len()
    );
    print_summary(&total);
    println!("\n  por conta");
    for s in &per {
        println!(
            "  {:<30} {:>7} cham. {:>9} tokens {:>14}  {} do custo no Opus 4.8",
            fit(&s.label, 30),
            s.calls,
            human(s.tokens.total()),
            usd(s.cost),
            pct(s.watch_cost_pct)
        );
    }
    println!("\n  (detalhe de uma conta: aic usage --config-dir <pasta>)");
    Ok(())
}

/// Hook do Claude Code: nunca falha alto (não pode atrapalhar a sessão).
fn hook() -> Result<()> {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&input) else {
        return Ok(());
    };
    let session = std::env::var("AIC_SESSION")
        .ok()
        .and_then(|s| s.parse().ok());
    let e = HookEvent::from_hook_input(&v, session, aic_term::now_ms());
    let _ = events::append(&e);
    Ok(())
}

/// statusLine das sessões do AIC: grava o snapshot (modelo, contexto, custo, limites) que a barra
/// de cima e a aba Tokens leem. Não imprime nada: o terminal fica sem statusline.
fn statusline() -> Result<()> {
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&input) {
        let snap = StatusSnapshot::from_json(&v);
        if !snap.session_id.is_empty() {
            let _ = paths::ensure_dirs();
            let path = StatusSnapshot::path_for(&snap.session_id);
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, serde_json::to_vec(&snap)?).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    Ok(())
}

/// Tamanhos do tema hicolor.
pub const ICON_SIZES: [u32; 7] = [16, 32, 48, 64, 128, 256, 512];

/// Gera `<dir>/aic-<N>.png` para cada tamanho de `ICON_SIZES`.
fn export_icon(dir: &str) -> Result<()> {
    if dir.is_empty() {
        bail!("uso: aic export-icon <dir>");
    }
    let dir = std::path::Path::new(dir);
    std::fs::create_dir_all(dir)?;
    for size in ICON_SIZES {
        let path = dir.join(format!("aic-{size}.png"));
        image::save_buffer(
            &path,
            &crate::icon_rgba(size),
            size,
            size,
            image::ExtendedColorType::Rgba8,
        )?;
        println!("{}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatos_do_usage() {
        assert_eq!(usd(1234.5), "US$ 1.234,50");
        assert_eq!(usd(0.004), "US$ 0,00");
        assert_eq!(usd(1_000_000.0), "US$ 1.000.000,00");
        assert_eq!(human(1_234_567), "1,2 M");
        assert_eq!(human(45_000), "45 k");
        assert_eq!(human(999), "999");
        assert_eq!(pct(16.25), "16,2%");
        assert_eq!(fit("abcdef", 4), "…def");
        assert_eq!(fit("abc", 4), "abc");
    }
}
