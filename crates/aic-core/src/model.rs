//! Tipos do domínio. Persistidos como JSON no SQLite (ver `store`).

use std::collections::HashMap;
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
/// Tag especial: assunto de estudo. Fica na aba Estudo e só aparece no Farol enquanto está sendo feita.
pub const TAG_STUDY: &str = "estudo";

/// Situação no backlog: fazendo agora, parada (comecei e larguei) ou não comecei.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Doing,
    Paused,
    Todo,
}

/// Item de checklist da primeira versão das subtarefas (dentro do JSON da tarefa).
/// Só é lido: o `Store` transforma cada um numa tarefa filha (`Task::parent`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Subtask {
    /// `text` era o nome na v1.
    #[serde(alias = "text")]
    pub title: String,
    #[serde(default)]
    pub done: bool,
}

/// Uma linha da lista de tarefas: título, data, tags e descrição. Não tem ligação com sessões.
/// Com `parent`, é subtarefa (filha) de outra tarefa; só um nível de profundidade.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: Id,
    pub title: String,
    /// Tarefa mãe. `None` = tarefa de primeiro nível.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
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
    /// Descrição (`m` na aba Tarefas).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    /// Motivo do bloqueio (`b`/`B` na aba Tarefas). Só aparece enquanto está bloqueada.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    /// Posição dentro do dia, ou entre as irmãs (`J`/`K` na aba Tarefas). Menor vem antes.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rank: f64,
    /// Checklist antigo: só é lido, pra virar tarefas filhas (ver `Store::open`).
    #[serde(default, skip_serializing)]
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
            parent: None,
            due: None,
            done: false,
            done_at: None,
            tags: vec![],
            notes: String::new(),
            reason: String::new(),
            rank: 0.0,
            subtasks: vec![],
            doing_since: None,
            paused_at: None,
            status: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Nova subtarefa (filha) de `parent`.
    pub fn child_of(parent: Id, title: impl Into<String>) -> Self {
        let mut t = Self::new(title);
        t.parent = Some(parent);
        t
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

    /// Onde a tarefa está no backlog (só o começar/parar, sem bloqueio nem review).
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
    /// Começar tira o bloqueio: quem está fazendo não está travado.
    pub fn toggle_doing(&mut self) -> bool {
        let now = Utc::now();
        if self.doing_since.take().is_some() {
            self.paused_at = Some(now);
            false
        } else {
            self.doing_since = Some(now);
            self.paused_at = None;
            self.tags.retain(|t| t != TAG_BLOCKED);
            true
        }
    }

    /// Para de fazer (fica parada). Não mexe se não estava fazendo.
    pub fn pause(&mut self) {
        if self.doing_since.take().is_some() {
            self.paused_at = Some(Utc::now());
        }
    }

    /// Tarefa nova (de primeiro nível) já nasce fazendo, menos as que nascem bloqueadas,
    /// em code review ou de estudo (essas ficam paradas até o `f`).
    pub fn start_if_new(&mut self) {
        if self.parent.is_none()
            && self.doing_since.is_none()
            && !self.blocked()
            && !self.in_review()
            && !self.is_study()
        {
            self.doing_since = Some(Utc::now());
            self.paused_at = None;
        }
    }

    /// De estudo (`#estudo`).
    pub fn is_study(&self) -> bool {
        self.tags.iter().any(|t| t == TAG_STUDY)
    }

    /// Esquece o fazendo/parada (a mãe, quando as filhas passam a mandar no status).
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

    /// Liga/desliga o bloqueio. Bloquear para de fazer (fica parada). O motivo fica guardado
    /// pra quando bloquear de novo. Devolve se ficou bloqueada.
    pub fn toggle_blocked(&mut self) -> bool {
        let on = self.toggle_tag(TAG_BLOCKED);
        if on {
            self.pause();
        }
        on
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

    /// Status desta tarefa sozinha, sem olhar as filhas.
    pub fn own_status(&self) -> Status {
        if self.done {
            Status::Done
        } else if self.doing_since.is_some() {
            Status::Doing
        } else if self.blocked() {
            Status::Blocked
        } else if self.in_review() {
            Status::Review
        } else if self.paused_at.is_some() {
            Status::Paused
        } else {
            Status::Todo
        }
    }

    /// Ajustes ao carregar tarefas gravadas por versões antigas:
    /// - v1: `Done`/`Archived` viram concluída;
    /// - bloqueada sem `reason`: o motivo estava em `notes` (o campo era "motivo / descrição").
    pub fn migrate(&mut self) {
        if matches!(self.status.take().as_deref(), Some("Done" | "Archived")) {
            self.done = true;
        }
        if self.blocked() && self.reason.trim().is_empty() && !self.notes.trim().is_empty() {
            self.reason = std::mem::take(&mut self.notes);
        }
    }
}

/// Status de uma tarefa no backlog. Numa mãe com filhas, vem das filhas (`derived_status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Nunca começada. Na tela entra junto com as paradas.
    Todo,
    /// Fazendo agora.
    Doing,
    /// Comecei e larguei.
    Paused,
    /// Em code review.
    Review,
    /// Bloqueada (com motivo).
    Blocked,
    /// Mãe com todas as filhas concluídas, mas ela mesma ainda aberta: falta só concluir.
    AllDone,
    Done,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Todo => "parada",
            Status::Doing => "fazendo agora",
            Status::Paused => "parada",
            Status::Review => "code review",
            Status::Blocked => "bloqueada",
            Status::AllDone => "tudo feito",
            Status::Done => "concluída",
        }
    }
}

/// Status da mãe a partir das filhas (`kids`, concluídas ou não). Sem filhas, é o dela.
///
/// 1. concluída é concluída; bloqueada à mão (`b` na mãe) prevalece;
/// 2. todas as filhas concluídas → `AllDone` (a mãe não se conclui sozinha);
/// 3. alguma filha aberta fazendo → fazendo;
/// 4. todas as abertas bloqueadas → bloqueada;
/// 5. todas as abertas em review ou bloqueadas (ao menos uma em review) → code review;
/// 6. alguma parada → parada;
/// 7. senão (as abertas nunca começadas, ou review misturado com nunca começadas) vale o
///    fazendo/parada da própria mãe: a tarefa nasce fazendo e continua assim até uma filha
///    começar ou parar (aí a mãe esquece o dela, ver `reset_stage`).
pub fn derived_status(parent: &Task, kids: &[&Task]) -> Status {
    if parent.done {
        return Status::Done;
    }
    if parent.blocked() {
        return Status::Blocked;
    }
    if kids.is_empty() {
        return parent.own_status();
    }
    let open: Vec<Status> = kids
        .iter()
        .filter(|k| !k.done)
        .map(|k| k.own_status())
        .collect();
    let all = |f: &dyn Fn(Status) -> bool| open.iter().all(|s| f(*s));
    let any = |s: Status| open.contains(&s);
    if open.is_empty() {
        Status::AllDone
    } else if any(Status::Doing) {
        Status::Doing
    } else if all(&|s| s == Status::Blocked) {
        Status::Blocked
    } else if all(&|s| matches!(s, Status::Review | Status::Blocked)) {
        Status::Review
    } else if any(Status::Paused) {
        Status::Paused
    } else {
        match parent.stage() {
            Stage::Doing => Status::Doing,
            Stage::Paused => Status::Paused,
            Stage::Todo => Status::Todo,
        }
    }
}

/// Motivos de bloqueio a mostrar: o da tarefa e, numa mãe, o de cada filha aberta bloqueada
/// (`título: motivo`).
pub fn blocked_reasons(t: &Task, kids: &[&Task]) -> Vec<String> {
    let mut out = Vec::new();
    if t.blocked() && !t.reason.trim().is_empty() {
        out.push(one_line(&t.reason));
    }
    for k in kids.iter().filter(|k| !k.done && k.blocked()) {
        out.push(if k.reason.trim().is_empty() {
            k.title.clone()
        } else {
            format!("{}: {}", k.title, one_line(&k.reason))
        });
    }
    out
}

fn one_line(s: &str) -> String {
    s.trim().replace('\n', " ")
}

/// Filhas de cada mãe, na ordem (rank, criação).
pub fn children_map(tasks: &[Task]) -> HashMap<Id, Vec<&Task>> {
    let mut m: HashMap<Id, Vec<&Task>> = HashMap::new();
    for t in tasks {
        if let Some(p) = t.parent {
            m.entry(p).or_default().push(t);
        }
    }
    for v in m.values_mut() {
        v.sort_by(|a, b| {
            (a.rank, a.created_at)
                .partial_cmp(&(b.rank, b.created_at))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    m
}

/// (concluídas, total) das filhas: o "2/6" da linha da mãe.
pub fn progress(kids: &[&Task]) -> (usize, usize) {
    (kids.iter().filter(|k| k.done).count(), kids.len())
}

/// Resumo curto das filhas abertas: "1 fazendo · 3 bloqueadas · 2 paradas".
/// Nunca começada conta como parada.
pub fn kids_summary(kids: &[&Task]) -> String {
    let order = [
        (Status::Doing, "fazendo", "fazendo"),
        (Status::Blocked, "bloqueada", "bloqueadas"),
        (Status::Review, "em review", "em review"),
        (Status::Paused, "parada", "paradas"),
    ];
    let mut parts = Vec::new();
    for (s, one, many) in order {
        let n = kids
            .iter()
            .filter(|k| !k.done)
            .map(|k| match k.own_status() {
                Status::Todo => Status::Paused,
                x => x,
            })
            .filter(|x| *x == s)
            .count();
        if n > 0 {
            parts.push(format!("{n} {}", if n == 1 { one } else { many }));
        }
    }
    parts.join(" · ")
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

#[cfg(test)]
mod tests {
    use super::*;

    fn kid(p: &Task, title: &str, s: Status) -> Task {
        let mut k = Task::child_of(p.id, title);
        match s {
            Status::Doing => {
                k.toggle_doing();
            }
            Status::Paused => {
                k.toggle_doing();
                k.toggle_doing();
            }
            Status::Blocked => {
                k.toggle_blocked();
                k.reason = format!("motivo {title}");
            }
            Status::Review => {
                k.toggle_tag(TAG_REVIEW);
            }
            Status::Done => {
                k.done = true;
                k.touch();
            }
            Status::Todo | Status::AllDone => {}
        }
        assert_eq!(k.own_status(), s, "montagem de {title}");
        k
    }

    fn derive(p: &Task, kids: &[Task]) -> Status {
        let refs: Vec<&Task> = kids.iter().collect();
        derived_status(p, &refs)
    }

    use Status::*;

    #[test]
    fn sem_filhas_vale_o_status_dela() {
        let mut t = Task::new("solta");
        assert_eq!(derive(&t, &[]), Todo);
        t.toggle_doing();
        assert_eq!(derive(&t, &[]), Doing);
        t.toggle_doing();
        assert_eq!(derive(&t, &[]), Paused);
        t.toggle_tag(TAG_REVIEW);
        assert_eq!(derive(&t, &[]), Review);
        t.toggle_blocked();
        assert_eq!(derive(&t, &[]), Blocked);
        t.done = true;
        assert_eq!(derive(&t, &[]), Done);
    }

    #[test]
    fn uma_filha_fazendo_puxa_a_mae_pra_fazendo() {
        // "Seguro": tudo bloqueado, mas uma filha em andamento
        let p = Task::new("Seguro");
        let kids = [
            kid(&p, "a", Blocked),
            kid(&p, "b", Blocked),
            kid(&p, "c", Doing),
            kid(&p, "d", Review),
            kid(&p, "e", Done),
        ];
        assert_eq!(derive(&p, &kids), Doing);
    }

    #[test]
    fn todas_abertas_bloqueadas_bloqueiam_a_mae_com_os_motivos() {
        let p = Task::new("Motor");
        let kids = [
            kid(&p, "a", Blocked),
            kid(&p, "b", Blocked),
            kid(&p, "c", Done),
        ];
        assert_eq!(derive(&p, &kids), Blocked);
        let refs: Vec<&Task> = kids.iter().collect();
        assert_eq!(blocked_reasons(&p, &refs), ["a: motivo a", "b: motivo b"]);
    }

    #[test]
    fn review_com_bloqueadas_vira_code_review() {
        let p = Task::new("p");
        assert_eq!(
            derive(&p, &[kid(&p, "a", Review), kid(&p, "b", Blocked)]),
            Review
        );
        assert_eq!(derive(&p, &[kid(&p, "a", Review)]), Review);
        // uma não comecei no meio: não está esperando ninguém
        assert_eq!(
            derive(&p, &[kid(&p, "a", Review), kid(&p, "b", Todo)]),
            Todo
        );
    }

    #[test]
    fn parada_e_nao_comecei() {
        let p = Task::new("p");
        assert_eq!(
            derive(
                &p,
                &[
                    kid(&p, "a", Paused),
                    kid(&p, "b", Todo),
                    kid(&p, "c", Blocked)
                ]
            ),
            Paused
        );
        assert_eq!(
            derive(&p, &[kid(&p, "a", Todo), kid(&p, "b", Review)]),
            Todo
        );
    }

    #[test]
    fn todas_concluidas_mostra_tudo_feito_sem_concluir_a_mae() {
        let mut p = Task::new("p");
        let kids = [kid(&p, "a", Done), kid(&p, "b", Done)];
        assert_eq!(derive(&p, &kids), AllDone);
        assert!(!p.done);
        p.done = true;
        assert_eq!(derive(&p, &kids), Done);
    }

    #[test]
    fn mae_bloqueada_a_mao_prevalece() {
        let mut p = Task::new("p");
        p.toggle_blocked();
        p.reason = "esperando o jurídico".into();
        let kids = [kid(&p, "a", Doing), kid(&p, "b", Blocked)];
        assert_eq!(derive(&p, &kids), Blocked);
        let refs: Vec<&Task> = kids.iter().collect();
        assert_eq!(
            blocked_reasons(&p, &refs),
            ["esperando o jurídico", "b: motivo b"]
        );
        // filha começada manda mais que o fazendo da própria mãe
        let mut q = Task::new("q");
        q.toggle_doing();
        assert_eq!(derive(&q, &[kid(&q, "a", Paused)]), Paused);
        assert_eq!(derive(&q, &[kid(&q, "a", Blocked)]), Blocked);
    }

    #[test]
    fn bloquear_para_e_comecar_desbloqueia() {
        let mut t = Task::new("x");
        t.toggle_doing();
        assert!(t.toggle_blocked());
        assert_eq!(t.own_status(), Blocked);
        assert!(t.paused_at.is_some());
        t.reason = "fica guardado".into();
        assert!(t.toggle_doing());
        assert!(!t.blocked());
        assert_eq!(t.reason, "fica guardado");
    }

    #[test]
    fn resumo_e_progresso_das_filhas() {
        let p = Task::new("p");
        let kids = [
            kid(&p, "a", Doing),
            kid(&p, "b", Blocked),
            kid(&p, "c", Blocked),
            kid(&p, "d", Todo),
            kid(&p, "e", Done),
        ];
        let refs: Vec<&Task> = kids.iter().collect();
        assert_eq!(progress(&refs), (1, 5));
        assert_eq!(kids_summary(&refs), "1 fazendo · 2 bloqueadas · 1 parada");
        let all = kids.to_vec();
        let m = children_map(&all);
        assert_eq!(m[&p.id].len(), 5);
    }

    #[test]
    fn bloqueada_antiga_move_o_motivo_das_notas() {
        let mut t = Task::new("x");
        t.toggle_tag(TAG_BLOCKED);
        t.notes = "Deploy APP".into();
        t.migrate();
        assert_eq!(t.reason, "Deploy APP");
        assert!(t.notes.is_empty());
        // não bloqueada: notes é descrição, fica
        let mut u = Task::new("y");
        u.notes = "Esperar Rafa".into();
        u.migrate();
        assert_eq!(u.notes, "Esperar Rafa");
    }

    #[test]
    fn filhas_nunca_comecadas_seguem_a_mae() {
        // mãe nasce fazendo; com filhas ainda não começadas continua fazendo
        let mut p = Task::new("Seguro");
        p.start_if_new();
        assert_eq!(derive(&p, &[kid(&p, "a", Todo), kid(&p, "b", Todo)]), Doing);
        p.toggle_doing();
        assert_eq!(derive(&p, &[kid(&p, "a", Todo)]), Paused);
        p.reset_stage();
        assert_eq!(derive(&p, &[kid(&p, "a", Todo)]), Todo);
    }

    #[test]
    fn tarefa_nova_nasce_fazendo_menos_estudo_bloqueada_e_review() {
        let mut t = Task::new("x");
        t.start_if_new();
        assert_eq!(t.own_status(), Doing);
        for tag in [TAG_STUDY, TAG_BLOCKED, TAG_REVIEW] {
            let mut u = Task::new("y");
            u.toggle_tag(tag);
            u.start_if_new();
            assert!(u.doing_since.is_none(), "{tag}");
        }
        let mut k = Task::child_of(t.id, "filha");
        k.start_if_new();
        assert_eq!(k.own_status(), Todo, "subtarefa nasce parada");
    }
}
