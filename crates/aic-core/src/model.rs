//! Tipos do domínio. Persistidos como JSON no SQLite (ver `store`).

use std::path::PathBuf;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub type Id = Uuid;

pub fn new_id() -> Id {
    Uuid::new_v4()
}

// ───────────────────────────── Workspace ─────────────────────────────

/// Nível acima das sessões: um contexto de trabalho (ex: "Sprint 42", "Infra").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Workspace {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    /// Ordem das sessões na grade/lista.
    #[serde(default)]
    pub sessions: Vec<Id>,
    /// Sessão com foco quando o workspace foi deixado.
    #[serde(default)]
    pub focused: Option<Id>,
    /// Ordem dos blocos (contextos) deste workspace.
    #[serde(default)]
    pub blocks: Vec<Id>,
    pub created_at: DateTime<Utc>,
}

impl Workspace {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            icon: String::new(),
            sessions: vec![],
            focused: None,
            blocks: vec![],
            created_at: Utc::now(),
        }
    }
}

// ───────────────────────────── Bloco ─────────────────────────────

/// Como os terminais de um bloco se arrumam.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum Split {
    /// Lado a lado.
    #[default]
    Row,
    /// Um embaixo do outro.
    Column,
    /// O primeiro grande à esquerda, o resto empilhado à direita (main-vertical do tmux).
    Main,
    /// Grade.
    Grid,
}

impl Split {
    pub const ALL: [Split; 4] = [Split::Row, Split::Main, Split::Column, Split::Grid];

    pub fn label(self) -> &'static str {
        match self {
            Split::Row => "lado a lado",
            Split::Column => "empilhado",
            Split::Main => "principal + pilha",
            Split::Grid => "grade",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

/// Uma sessão da barra: um contexto de trabalho (um repo, um card) com seus terminais.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Block {
    pub id: Id,
    pub workspace: Id,
    pub name: String,
    #[serde(default)]
    pub color: u8,
    /// Terminais, em ordem.
    #[serde(default)]
    pub panes: Vec<Id>,
    #[serde(default)]
    pub split: Split,
    #[serde(default)]
    pub focused: Option<Id>,
    pub created_at: DateTime<Utc>,
}

impl Block {
    pub fn new(workspace: Id, name: impl Into<String>) -> Self {
        Self {
            id: new_id(),
            workspace,
            name: name.into(),
            color: 0,
            panes: vec![],
            split: Split::Row,
            focused: None,
            created_at: Utc::now(),
        }
    }
}

// ───────────────────────────── Sessão ─────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(tag = "type", content = "cmd")]
pub enum SessionKind {
    /// `claude --session-id/--resume`
    #[default]
    Claude,
    /// Shell interativo.
    Shell,
    /// Comando qualquer (ex: `npm run dev`). Relançado ao restaurar o cache.
    Command(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Session {
    pub id: Id,
    pub workspace: Id,
    /// Bloco ao qual o terminal pertence.
    #[serde(default)]
    pub block: Option<Id>,
    pub name: String,
    pub kind: SessionKind,
    pub cwd: PathBuf,
    /// Nome do repo (`api-pagamentos`) quando o cwd está em `repos/`.
    #[serde(default)]
    pub repo: Option<String>,
    /// Worktree criado para esta sessão (removível ao fechar).
    #[serde(default)]
    pub worktree: Option<PathBuf>,
    /// Session id do Claude Code (`--session-id`). Igual ao `id` por padrão.
    pub claude_session: Id,
    #[serde(default)]
    pub color: u8,
    /// Args extras pro claude (ex: `--model opus`, `--permission-mode plan`).
    #[serde(default)]
    pub claude_args: Vec<String>,
    /// Primeira mensagem pro Claude (só na criação; o app limpa depois de usar).
    #[serde(default)]
    pub initial_prompt: Option<String>,
    /// Notas em Markdown da sessão (painel de notas, `Ctrl+B e`).
    #[serde(default)]
    pub notes: String,
    pub created_at: DateTime<Utc>,
}

impl Session {
    pub fn new(workspace: Id, name: impl Into<String>, kind: SessionKind, cwd: PathBuf) -> Self {
        let id = new_id();
        Self {
            id,
            workspace,
            block: None,
            name: name.into(),
            kind,
            cwd,
            repo: None,
            worktree: None,
            claude_session: id,
            color: 0,
            claude_args: vec![],
            initial_prompt: None,
            notes: String::new(),
            created_at: Utc::now(),
        }
    }
}

/// Estado ao vivo da sessão (não persistido).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionState {
    #[default]
    Boot,
    /// Claude trabalhando (prompt enviado, ainda sem Stop).
    Working,
    /// Esperando o usuário digitar.
    Idle,
    /// Pediu permissão / mandou notificação: precisa de você.
    Waiting,
    /// Terminou o turno e você ainda não olhou.
    Done,
    /// Processo morreu.
    GameOver,
}

impl SessionState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Boot => "BOOT",
            Self::Working => "WORKING",
            Self::Idle => "IDLE",
            Self::Waiting => "WAITING",
            Self::Done => "DONE",
            Self::GameOver => "EXITED",
        }
    }

    /// Precisa da atenção do usuário (entra no "próxima aguardando").
    pub fn needs_attention(self) -> bool {
        matches!(self, Self::Waiting | Self::Done)
    }
}

// ───────────────────────────── Tarefa ─────────────────────────────

fn is_zero(n: &f64) -> bool {
    *n == 0.0
}

/// Tag especial: a tarefa fica vermelha e o motivo vai em `notes`.
pub const TAG_BLOCKED: &str = "bloqueado";
/// Tag especial: a tarefa está em code review (esperando alguém revisar).
pub const TAG_REVIEW: &str = "review";

/// Situação no backlog: fazendo agora, parada (comecei e larguei) ou não comecei.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Doing,
    Paused,
    Todo,
}

/// Item de checklist dentro de uma tarefa.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Subtask {
    /// `text` era o nome na v1.
    #[serde(alias = "text")]
    pub title: String,
    #[serde(default)]
    pub done: bool,
}

/// Uma linha da lista de tarefas: título, data, tags e descrição. Não tem ligação com sessões.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: Id,
    pub title: String,
    #[serde(default)]
    pub due: Option<NaiveDate>,
    #[serde(default)]
    pub done: bool,
    /// Quando foi concluída (o `touch` cuida). Concluídas antigas não têm: vale o `updated_at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at: Option<DateTime<Utc>>,
    /// Tags, sem o `#`, em minúsculas (`bloqueado`, `infra`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Descrição ou motivo do bloqueio (`m` na aba Tarefas).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Posição dentro do dia (`J`/`K` na aba Tarefas). Menor vem antes.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rank: f64,
    /// Checklist da tarefa (`s` na aba Tarefas, `aic sub`). Tarefas antigas vêm sem.
    #[serde(default)]
    pub subtasks: Vec<Subtask>,
    /// Desde quando estou fazendo agora (`f` na aba Tarefas). `None` = não está sendo feita.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing_since: Option<DateTime<Utc>>,
    /// Quando parei de fazer: já comecei e larguei. `None` = nunca comecei (ou estou fazendo).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_at: Option<DateTime<Utc>>,
    /// Status de antes da v2: só é lido, pra virar `done` (ver `Store::tasks`).
    #[serde(default, skip_serializing)]
    pub status: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Task {
    pub fn new(title: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            id: new_id(),
            title: title.into(),
            due: None,
            done: false,
            done_at: None,
            tags: vec![],
            notes: String::new(),
            rank: 0.0,
            subtasks: vec![],
            doing_since: None,
            paused_at: None,
            status: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Marca a mudança; ao concluir guarda a hora, ao reabrir esquece.
    pub fn touch(&mut self) {
        let now = Utc::now();
        self.updated_at = now;
        if !self.done {
            self.done_at = None;
        } else {
            if self.done_at.is_none() {
                self.done_at = Some(now);
            }
            // concluída sai do backlog
            self.doing_since = None;
            self.paused_at = None;
        }
    }

    /// Onde a tarefa está no backlog.
    pub fn stage(&self) -> Stage {
        if self.doing_since.is_some() {
            Stage::Doing
        } else if self.paused_at.is_some() {
            Stage::Paused
        } else {
            Stage::Todo
        }
    }

    /// `f`: começa a fazer, ou para (e fica como parada). Devolve se ficou fazendo.
    pub fn toggle_doing(&mut self) -> bool {
        let now = Utc::now();
        if self.doing_since.take().is_some() {
            self.paused_at = Some(now);
            false
        } else {
            self.doing_since = Some(now);
            self.paused_at = None;
            true
        }
    }

    /// Volta pra "não comecei".
    pub fn reset_stage(&mut self) {
        self.doing_since = None;
        self.paused_at = None;
    }

    /// Hora da conclusão (as antigas usam a última mudança).
    pub fn finished_at(&self) -> Option<DateTime<Utc>> {
        self.done.then(|| self.done_at.unwrap_or(self.updated_at))
    }

    pub fn blocked(&self) -> bool {
        self.tags.iter().any(|t| t == TAG_BLOCKED)
    }

    /// Adiciona uma subtarefa no fim. Título vazio não entra. Devolve a posição (0-based).
    pub fn add_subtask(&mut self, title: &str) -> Option<usize> {
        let title = title.trim();
        if title.is_empty() {
            return None;
        }
        self.subtasks.push(Subtask {
            title: title.to_string(),
            done: false,
        });
        Some(self.subtasks.len() - 1)
    }

    /// Marca/desmarca a subtarefa `i` (0-based). Devolve como ficou, ou `None` se não existe.
    pub fn toggle_subtask(&mut self, i: usize) -> Option<bool> {
        let s = self.subtasks.get_mut(i)?;
        s.done = !s.done;
        Some(s.done)
    }

    /// (concluídas, total) das subtarefas: o "2/5" da linha.
    pub fn subtask_progress(&self) -> (usize, usize) {
        let done = self.subtasks.iter().filter(|s| s.done).count();
        (done, self.subtasks.len())
    }

    /// Em code review (`#review`, ou `r` na aba Tarefas).
    pub fn in_review(&self) -> bool {
        self.tags.iter().any(|t| t == TAG_REVIEW)
    }

    /// Põe a tag se não tiver, tira se tiver. Devolve se ficou com ela.
    pub fn toggle_tag(&mut self, tag: &str) -> bool {
        let tag = normalize_tag(tag);
        if let Some(i) = self.tags.iter().position(|t| *t == tag) {
            self.tags.remove(i);
            false
        } else {
            self.tags.push(tag);
            true
        }
    }

    /// Tarefa salva pela v1: `Done`/`Archived` viram concluída.
    pub fn migrate(&mut self) {
        if matches!(self.status.take().as_deref(), Some("Done" | "Archived")) {
            self.done = true;
        }
    }
}

/// `#Infra` → `infra`. Vazio quando não sobra nada.
pub fn normalize_tag(s: &str) -> String {
    s.trim().trim_start_matches('#').trim().to_lowercase()
}

/// `#a #b`, `a, b` ou `a b` → tags sem repetir, na ordem.
pub fn parse_tags(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in s.split(|c: char| c == ',' || c.is_whitespace()) {
        let t = normalize_tag(w);
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}
