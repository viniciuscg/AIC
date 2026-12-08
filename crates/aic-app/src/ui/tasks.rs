//! Aba Tarefas, no jeito do "Próximos" do Todoist: data + tarefa, agrupadas por dia. Não tem
//! ligação nenhuma com sessões ou terminais.
//!
//! Tudo tem tecla (fora dos campos): `n` escreve, `h/l` escolhe o dia da nova, `j/k` anda, `J/K` sobe/desce
//! no dia, `x` conclui, `e` edita, `< >` muda o dia, `1 2 3 0` hoje/amanhã/semana/sem data, `H` atrasadas pra
//! hoje, `d` apaga, `u` desfaz, `o` abre o link, `c` alterna Em andamento / Backlog / Concluídas, `f` fazendo/parada, `F` volta pra não comecei, `t` tags, `b` bloqueia (pede o motivo), `B` edita o motivo,
//! `r` code review, `m` descrição, `s` abre/fecha as subtarefas (`S` escreve uma nova), `Esc` volta pros terminais. `#tag` no texto da tarefa nova também vira tag.
//!
//! Subtarefa é tarefa de verdade (`Task::parent`), com os mesmos atalhos. As listas mostram só as
//! tarefas mães; as filhas aparecem embaixo quando a mãe está aberta. O status da mãe com filhas
//! vem delas (`aic_core::derived_status`).

use aic_core::quickadd::{self, due_label, parse_date};
use aic_core::{
    Id, Stage, Status, TAG_BLOCKED, TAG_REVIEW, Task, blocked_reasons, children_map,
    derived_status, kids_summary, parse_tags, progress,
};
use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, Utc};
use egui::{Align, Color32, FontId, Key, Layout, Modifiers, RichText, Sense, Stroke, TextEdit, Ui};

use crate::app::{App, ToastKind, View};
use crate::theme::Theme;

/// Dias sempre mostrados (hoje + 6), mesmo vazios, como o Todoist.
const DAYS_SHOWN: i64 = 7;
/// Dias na régua do topo.
const STRIP_DAYS: i64 = 14;
const MAX_WIDTH: f32 = 900.0;

pub struct TasksState {
    pub input: String,
    /// Data da tarefa nova, como digitada (`hoje`, `sex`, `15/11`).
    pub date: String,
    pub selected: Option<Id>,
    pub focus_input: bool,
    pub editing: Option<(Id, Field, String)>,
    /// Pede o foco pro campo de edição só no frame em que ele abre: pedir todo frame
    /// roubava o foco do campo de tarefa nova (que parava de aceitar digitação).
    edit_focus: bool,
    /// Mães com as subtarefas abertas (`s` ou a seta na linha).
    expanded: HashSet<Id>,
    /// Texto do campo "nova subtarefa" de cada mãe aberta.
    sub_input: HashMap<Id, String>,
    /// Põe o foco no campo de nova subtarefa desta tarefa (uma vez).
    focus_sub: Option<Id>,
    /// Mãe da tarefa selecionada (quando é uma filha), atualizada a cada frame.
    selected_parent: Option<Id>,
    /// Em andamento ou Concluídas (a segunda linha da barra).
    pub tab: Tab,
    scroll_to: Option<NaiveDate>,
    /// O que o último `d` apagou (a tarefa e as filhas), pro `u`.
    undo: Vec<Task>,
}

impl Default for TasksState {
    fn default() -> Self {
        Self {
            input: String::new(),
            date: "hoje".into(),
            selected: None,
            focus_input: false,
            editing: None,
            edit_focus: false,
            expanded: HashSet::new(),
            sub_input: HashMap::new(),
            focus_sub: None,
            selected_parent: None,
            tab: Tab::Open,
            scroll_to: None,
            undo: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Open,
    /// Fazendo agora · Não comecei · Paradas · Code review · Bloqueadas (só as mães).
    Backlog,
    Done,
}

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Tab::Open => "Em andamento",
            Tab::Backlog => "Backlog",
            Tab::Done => "Concluídas",
        }
    }
}

/// Troca a subaba (o `c`).
pub fn set_tab(st: &mut TasksState, tab: Tab) {
    if st.tab != tab {
        st.tab = tab;
        st.selected = None;
        st.editing = None;
    }
}

/// Concluídas agrupadas pelo dia (local) em que foram concluídas, a mais recente primeiro.
pub fn done_groups(tasks: &[Task]) -> Vec<(NaiveDate, Vec<&Task>)> {
    let mut done: Vec<&Task> = tasks.iter().filter(|t| t.done).collect();
    done.sort_by_key(|t| std::cmp::Reverse(t.finished_at()));
    let mut out: Vec<(NaiveDate, Vec<&Task>)> = Vec::new();
    for t in done {
        let Some(at) = t.finished_at() else { continue };
        let day = at.with_timezone(&Local).date_naive();
        match out.last_mut() {
            Some((d, v)) if *d == day => v.push(t),
            _ => out.push((day, vec![t])),
        }
    }
    out
}

/// Quantas concluídas desde `since` (dia local, inclusive).
pub fn done_since(tasks: &[Task], since: NaiveDate) -> usize {
    tasks
        .iter()
        .filter_map(|t| t.finished_at())
        .filter(|at| at.with_timezone(&Local).date_naive() >= since)
        .count()
}

/// O que o campo de edição da linha está mexendo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Title,
    Tags,
    /// Descrição.
    Notes,
    /// Motivo do bloqueio.
    Reason,
}

impl Field {
    fn prefix(self) -> &'static str {
        match self {
            Field::Title => "",
            Field::Tags => "tags",
            Field::Notes => "descrição",
            Field::Reason => "motivo",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Field::Title => "",
            Field::Tags => "#infra #bloqueado #review  (Enter salva · Esc cancela)",
            Field::Notes => "o que é, links, detalhes  (Enter salva · Esc cancela)",
            Field::Reason => "por que está bloqueada  (Enter salva · Esc cancela)",
        }
    }

    fn initial(self, t: &Task) -> String {
        match self {
            Field::Title => t.title.clone(),
            Field::Tags => t.tags.iter().map(|g| format!("#{g} ")).collect(),
            Field::Notes => t.notes.trim().replace('\n', " "),
            Field::Reason => t.reason.trim().replace('\n', " "),
        }
    }
}

fn start_edit(st: &mut TasksState, t: &Task, f: Field) {
    begin_edit(st, t.id, f, f.initial(t));
}

fn begin_edit(st: &mut TasksState, id: Id, f: Field, text: String) {
    st.editing = Some((id, f, text));
    st.edit_focus = true;
}

/// A tarefa é de primeiro nível? Filha cuja mãe sumiu também conta, pra não ficar invisível.
fn is_root(t: &Task, ids: &HashSet<Id>) -> bool {
    t.parent.is_none_or(|p| !ids.contains(&p))
}

/// Tarefas de primeiro nível (mães e tarefas sem filhas).
pub fn roots(tasks: &[Task]) -> Vec<&Task> {
    let ids: HashSet<Id> = tasks.iter().map(|t| t.id).collect();
    tasks.iter().filter(|t| is_root(t, &ids)).collect()
}

/// Filhas de `id`, na ordem.
fn kids_of(tasks: &[Task], id: Id) -> Vec<&Task> {
    children_map(tasks).remove(&id).unwrap_or_default()
}

/// Status de cada mãe aberta (e de cada tarefa sem filhas), derivado das filhas.
pub fn root_statuses(tasks: &[Task]) -> Vec<(&Task, Status)> {
    let kids = children_map(tasks);
    roots(tasks)
        .into_iter()
        .filter(|t| !t.done)
        .map(|t| {
            let k = kids.get(&t.id).map(Vec::as_slice).unwrap_or(&[]);
            (t, derived_status(t, k))
        })
        .collect()
}

/// A lista achatada pro teclado: as mães e, das abertas, as filhas logo embaixo.
fn cursors(ids: impl Iterator<Item = Id>, tasks: &[Task], expanded: &HashSet<Id>) -> Vec<Id> {
    let kids = children_map(tasks);
    let mut out = Vec::new();
    for id in ids {
        out.push(id);
        if expanded.contains(&id)
            && let Some(k) = kids.get(&id)
        {
            out.extend(k.iter().map(|t| t.id));
        }
    }
    out
}

/// `s`: abre/fecha as subtarefas. Abrir uma tarefa sem nenhuma já põe o cursor no campo.
fn toggle_expanded(st: &mut TasksState, t: &Task, has_kids: bool) {
    if st.expanded.remove(&t.id) {
        // o cursor estava numa filha que sumiu: volta pra mãe
        if st.selected.is_some_and(|s| s != t.id) && st.selected_parent == Some(t.id) {
            st.selected = Some(t.id);
        }
    } else {
        st.expanded.insert(t.id);
        if !has_kids {
            st.focus_sub = Some(t.id);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Group {
    Overdue,
    Day(NaiveDate),
    Later,
    NoDate,
    /// Na subaba Concluídas: mostra a hora em que concluiu.
    Finished,
    /// Filha, embaixo da mãe aberta.
    Child,
    /// Na subaba Backlog: uma seção por status (fazendo agora inclui as mães com tudo feito).
    Status(Status),
}

/// Backlog: só as mães (e tarefas sem filhas), por status derivado, na ordem
/// Fazendo agora · Não comecei · Paradas · Code review · Bloqueadas.
/// Seções vazias não aparecem, menos o "Fazendo agora".
pub fn backlog_groups(tasks: &[Task]) -> Vec<(Group, Vec<&Task>)> {
    let kids = children_map(tasks);
    let none: Vec<&Task> = Vec::new();
    let open = root_statuses(tasks);
    let pick = |f: &dyn Fn(Status) -> bool| -> Vec<&Task> {
        open.iter()
            .filter(|(_, s)| f(*s))
            .map(|(t, _)| *t)
            .collect()
    };
    let k = |t: &Task| kids.get(&t.id).unwrap_or(&none);
    // fazendo: as com tudo feito primeiro (só falta concluir), depois quem começou antes
    let mut doing = pick(&|s| matches!(s, Status::Doing | Status::AllDone));
    doing.sort_by_key(|t| {
        let since = std::iter::once(*t)
            .chain(k(t).iter().copied().filter(|c| !c.done))
            .filter_map(|c| c.doing_since)
            .min();
        (since.is_some(), since)
    });
    let mut todo = pick(&|s| s == Status::Todo);
    todo.sort_by(|a, b| {
        // com data primeiro, depois sem data
        (a.due.is_none(), a.due, a.rank, a.created_at)
            .partial_cmp(&(b.due.is_none(), b.due, b.rank, b.created_at))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let last_pause = |t: &Task| {
        std::iter::once(t)
            .chain(k(t).iter().copied())
            .filter_map(|c| c.paused_at)
            .max()
    };
    let mut paused = pick(&|s| s == Status::Paused);
    paused.sort_by_key(|t| std::cmp::Reverse(last_pause(t)));
    let mut review = pick(&|s| s == Status::Review);
    review.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    let mut blocked = pick(&|s| s == Status::Blocked);
    blocked.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
    let mut out = vec![(Group::Status(Status::Doing), doing)];
    for (s, v) in [
        (Status::Todo, todo),
        (Status::Paused, paused),
        (Status::Review, review),
        (Status::Blocked, blocked),
    ] {
        if !v.is_empty() {
            out.push((Group::Status(s), v));
        }
    }
    out
}

/// "agora", "5 min", "3 h", "2 d".
fn ago(at: DateTime<Utc>) -> String {
    let m = (Utc::now() - at).num_minutes().max(0);
    match m {
        0 => "agora".into(),
        1..=59 => format!("{m} min"),
        60..=1439 => format!("{} h", m / 60),
        _ => format!("{} d", m / 1440),
    }
}

/// Grupos e suas tarefas abertas, na ordem da tela.
/// Só as mães (e tarefas sem filhas); as filhas aparecem embaixo da mãe aberta.
pub fn groups(tasks: &[Task], today: NaiveDate) -> Vec<(Group, Vec<&Task>)> {
    let mut open: Vec<&Task> = roots(tasks).into_iter().filter(|t| !t.done).collect();
    open.sort_by(|a, b| {
        (a.due, a.rank, a.created_at)
            .partial_cmp(&(b.due, b.rank, b.created_at))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut out: Vec<(Group, Vec<&Task>)> = Vec::with_capacity(DAYS_SHOWN as usize + 3);
    let overdue: Vec<&Task> = open
        .iter()
        .copied()
        .filter(|t| t.due.is_some_and(|d| d < today))
        .collect();
    if !overdue.is_empty() {
        out.push((Group::Overdue, overdue));
    }
    for i in 0..DAYS_SHOWN {
        let day = today + Duration::days(i);
        out.push((
            Group::Day(day),
            open.iter()
                .copied()
                .filter(|t| t.due == Some(day))
                .collect(),
        ));
    }
    let horizon = today + Duration::days(DAYS_SHOWN);
    let later: Vec<&Task> = open
        .iter()
        .copied()
        .filter(|t| t.due.is_some_and(|d| d >= horizon))
        .collect();
    if !later.is_empty() {
        out.push((Group::Later, later));
    }
    let nodate: Vec<&Task> = open.iter().copied().filter(|t| t.due.is_none()).collect();
    if !nodate.is_empty() {
        out.push((Group::NoDate, nodate));
    }
    out
}

/// Quantas abertas pra hoje ou atrasadas (o número na barra).
pub fn due_now(tasks: &[Task], today: NaiveDate) -> usize {
    tasks
        .iter()
        .filter(|t| !t.done && t.due.is_some_and(|d| d <= today))
        .count()
}

fn weekday(d: NaiveDate) -> &'static str {
    ["seg", "ter", "qua", "qui", "sex", "sáb", "dom"][d.weekday().num_days_from_monday() as usize]
}

fn month(d: NaiveDate) -> &'static str {
    [
        "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
    ][d.month0() as usize]
}

fn day_title(d: NaiveDate, today: NaiveDate) -> String {
    let base = format!("{} {} {}", weekday(d), d.day(), month(d));
    match (d - today).num_days() {
        0 => format!("Hoje · {base}"),
        1 => format!("Amanhã · {base}"),
        _ => base,
    }
}

fn first_url(s: &str) -> Option<&str> {
    s.split_whitespace()
        .find(|w| w.starts_with("https://") || w.starts_with("http://"))
}

/// Abre o campo de escrever (o `Ctrl+B t`).
pub fn open(app: &mut App) {
    app.set_view(View::Tasks);
    app.tasks_ui.focus_input = true;
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let theme = app.theme.clone();
    let today = Local::now().date_naive();
    let mut st = std::mem::take(&mut app.tasks_ui);

    // Lista achatada, pra andar no teclado.
    let ids: Vec<Id> = match st.tab {
        Tab::Open => groups(&app.tasks, today)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|t| t.id))
            .collect(),
        Tab::Backlog => backlog_groups(&app.tasks)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|t| t.id))
            .collect(),
        Tab::Done => done_groups(&app.tasks)
            .iter()
            .flat_map(|(_, v)| v.iter().map(|t| t.id))
            .collect(),
    };
    // Concluídas é uma lista corrida (mães e filhas), sem abrir
    let none = HashSet::new();
    let expanded = if st.tab == Tab::Done {
        &none
    } else {
        &st.expanded
    };
    let order = cursors(ids.into_iter(), &app.tasks, expanded);
    st.selected_parent = st
        .selected
        .and_then(|s| app.tasks.iter().find(|t| t.id == s))
        .and_then(|t| t.parent);
    if app.modal.is_none() && !ui.ctx().egui_wants_keyboard_input() && st.editing.is_none() {
        keys(app, ui, &mut st, &order, today);
    }

    // coluna centralizada, ocupando a altura toda
    let area = ui.available_rect_before_wrap();
    let width = MAX_WIDTH.min(area.width());
    let column = egui::Rect::from_center_size(area.center(), egui::vec2(width, area.height()));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(column));
    match st.tab {
        Tab::Open => {
            strip(app, &mut c, &mut st, today, &theme);
            c.add_space(8.0);
            composer(app, &mut c, &mut st, today, &theme);
            c.add_space(10.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut c, |ui| list(app, ui, &mut st, today, &theme));
        }
        Tab::Backlog => {
            c.label(RichText::new(BACKLOG_KEYS).small().color(theme.faint));
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut c, |ui| backlog_list(app, ui, &mut st, today, &theme));
        }
        Tab::Done => {
            done_summary(app, &mut c, today, &theme);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(&mut c, |ui| done_list(app, ui, &mut st, today, &theme));
        }
    }
    ui.allocate_rect(area, Sense::hover());
    app.tasks_ui = st;
}

const BACKLOG_KEYS: &str = "só as mães · s abre as subtarefas · S nova subtarefa · f começa / para · F não comecei · b bloqueia · B motivo · r code review · m descrição · x conclui · c troca a subaba";

fn keys(app: &mut App, ui: &Ui, st: &mut TasksState, order: &[Id], today: NaiveDate) {
    let press = |k: Key| ui.input_mut(|i| crate::actions::consume_exact(i, Modifiers::NONE, k));
    let text = |c: &str| {
        ui.input_mut(|i| {
            let before = i.events.len();
            i.events
                .retain(|e| !matches!(e, egui::Event::Text(t) if t == c));
            i.events.len() != before
        })
    };
    let pos = st.selected.and_then(|s| order.iter().position(|c| *c == s));
    let step = |d: i32| -> Option<Id> {
        if order.is_empty() {
            return None;
        }
        let n = order.len() as i32;
        let i = pos.map_or(if d > 0 { 0 } else { n - 1 }, |p| {
            (p as i32 + d).clamp(0, n - 1)
        });
        Some(order[i as usize])
    };
    for (k1, k2, d) in [(Key::J, Key::ArrowDown, 1), (Key::K, Key::ArrowUp, -1)] {
        if (press(k1) || press(k2))
            && let Some(id) = step(d)
        {
            st.selected = Some(id);
        }
    }
    if press(Key::N) || press(Key::A) {
        set_tab(st, Tab::Open);
        st.focus_input = true;
    }
    if press(Key::C) {
        let next = match st.tab {
            Tab::Open => Tab::Backlog,
            Tab::Backlog => Tab::Done,
            Tab::Done => Tab::Open,
        };
        set_tab(st, next);
        return;
    }
    // h/l: o dia da tarefa nova, na régua
    let day_step = if press(Key::H) {
        -1
    } else if press(Key::L) {
        1
    } else {
        0
    };
    if day_step != 0 {
        let base = parse_date(st.date.trim(), today).unwrap_or(today);
        let d = (base + Duration::days(day_step)).max(today);
        st.date = d.format("%d/%m/%Y").to_string();
        st.scroll_to = Some(d);
    }
    if text("H") {
        send_overdue_to_today(app, today);
    }
    if press(Key::U) && !st.undo.is_empty() {
        let back = std::mem::take(&mut st.undo);
        app.toast(&format!("Voltou: {}", back[0].title), ToastKind::Ok);
        for t in back {
            app.save_task(t);
        }
    }
    if press(Key::Escape) {
        app.set_view(View::Sessions);
        return;
    }
    let Some(id) = st.selected.filter(|s| order.contains(s)) else {
        return;
    };
    let Some(t) = app.tasks.iter().find(|t| t.id == id).cloned() else {
        return;
    };
    let has_kids = app.tasks.iter().any(|k| k.parent == Some(id));
    // pra onde o cursor vai quando a tarefa sai da lista: a próxima que não é filha dela
    let next_after = pos
        .and_then(|p| {
            let gone =
                |c: &Id| *c == id || app.tasks.iter().any(|k| k.id == *c && k.parent == Some(id));
            order[p + 1..]
                .iter()
                .find(|c| !gone(c))
                .or_else(|| order[..p].iter().rev().find(|c| !gone(c)))
        })
        .copied();
    if press(Key::X) || press(Key::Space) {
        conclude(app, id);
        // filha concluída continua embaixo da mãe; a mãe (ou a reaberta) sai da lista
        if t.parent.is_none() || st.tab == Tab::Done {
            st.selected = next_after;
        }
    }
    if press(Key::D) || press(Key::Delete) {
        remove(app, st, id);
        st.selected = next_after;
    }
    if press(Key::E) || press(Key::Enter) {
        start_edit(st, &t, Field::Title);
    }
    // s / S numa filha valem pra mãe dela
    let mother = t
        .parent
        .and_then(|p| app.tasks.iter().find(|m| m.id == p).cloned())
        .unwrap_or_else(|| t.clone());
    if text("S") && !mother.done {
        st.expanded.insert(mother.id);
        st.focus_sub = Some(mother.id);
    }
    if press(Key::S) && st.tab != Tab::Done {
        let mother_kids = app.tasks.iter().any(|k| k.parent == Some(mother.id));
        toggle_expanded(st, &mother, mother_kids);
    }
    if press(Key::T) {
        start_edit(st, &t, Field::Tags);
    }
    if press(Key::M) {
        start_edit(st, &t, Field::Notes);
    }
    if text("B") {
        start_edit(st, &t, Field::Reason);
    }
    if press(Key::B) {
        toggle_blocked(app, st, &t);
    }
    if press(Key::R) {
        toggle_review(app, id);
    }
    if !t.done && text("F") {
        if has_kids {
            app.toast(
                "A mãe segue as subtarefas: F numa subtarefa",
                ToastKind::Info,
            );
        } else {
            app.update_task(id, |x| x.reset_stage());
        }
    }
    if !t.done && press(Key::F) {
        toggle_doing(app, st, id);
    }
    if press(Key::O)
        && let Some(url) = first_url(&t.title)
    {
        let _ = open::that_detached(url);
    }
    for (key, due) in [
        (Key::Num1, Some(today)),
        (Key::Num2, Some(today + Duration::days(1))),
        (Key::Num3, Some(today + Duration::days(7))),
        (Key::Num0, None),
    ] {
        if press(key) {
            app.update_task(id, |t| t.due = due);
        }
    }
    if text(">") {
        shift(app, id, 1, today);
    }
    if text("<") {
        shift(app, id, -1, today);
    }
    if text("K") {
        reorder(app, id, Move::Up);
    }
    if text("J") {
        reorder(app, id, Move::Down);
    }
    if press(Key::Home) {
        reorder(app, id, Move::Top);
    }
    if press(Key::End) {
        reorder(app, id, Move::Bottom);
    }
}

/// Para onde a tarefa anda dentro do dia (ou entre as irmãs).
#[derive(Clone, Copy)]
enum Move {
    Up,
    Down,
    Top,
    Bottom,
}

/// Nova ordem com `id` movida: entre as irmãs (filha) ou entre as mães abertas do mesmo dia.
/// Devolve (id, rank) de todas da vizinhança, ou nada se já está no lugar.
fn reordered(tasks: &[Task], id: Id, mv: Move) -> Vec<(Id, f64)> {
    let Some(me) = tasks.iter().find(|t| t.id == id) else {
        return vec![];
    };
    let ids: HashSet<Id> = tasks.iter().map(|t| t.id).collect();
    let mut day: Vec<&Task> = if is_root(me, &ids) {
        tasks
            .iter()
            .filter(|t| !t.done && t.due == me.due && is_root(t, &ids))
            .collect()
    } else {
        tasks.iter().filter(|t| t.parent == me.parent).collect()
    };
    day.sort_by(|a, b| {
        (a.rank, a.created_at)
            .partial_cmp(&(b.rank, b.created_at))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let Some(p) = day.iter().position(|t| t.id == id) else {
        return vec![];
    };
    let last = day.len() - 1;
    let q = match mv {
        Move::Up => p.saturating_sub(1),
        Move::Down => (p + 1).min(last),
        Move::Top => 0,
        Move::Bottom => last,
    };
    if q == p {
        return vec![];
    }
    let t = day.remove(p);
    day.insert(q, t);
    day.iter()
        .enumerate()
        .map(|(i, t)| (t.id, i as f64))
        .collect()
}

fn reorder(app: &mut App, id: Id, mv: Move) {
    for (tid, rank) in reordered(&app.tasks, id, mv) {
        if app.tasks.iter().any(|t| t.id == tid && t.rank != rank) {
            app.update_task(tid, |t| t.rank = rank);
        }
    }
}

/// O que o `f` numa mãe com filhas faz: se alguma filha está sendo feita, para todas;
/// senão começa a primeira aberta que não está bloqueada nem em review.
fn mother_doing_plan(kids: &[&Task]) -> MotherDoing {
    let doing: Vec<Id> = kids
        .iter()
        .filter(|k| !k.done && k.doing_since.is_some())
        .map(|k| k.id)
        .collect();
    if !doing.is_empty() {
        return MotherDoing::Stop(doing);
    }
    kids.iter()
        .find(|k| !k.done && matches!(k.own_status(), Status::Todo | Status::Paused))
        .map_or(MotherDoing::Nothing, |k| MotherDoing::Start(k.id))
}

#[derive(Debug, PartialEq)]
enum MotherDoing {
    Stop(Vec<Id>),
    Start(Id),
    Nothing,
}

/// `f`: começa a fazer ou para, com um aviso. Numa mãe com filhas, age nas filhas.
fn toggle_doing(app: &mut App, st: &mut TasksState, id: Id) {
    let kids: Vec<Task> = kids_of(&app.tasks, id).into_iter().cloned().collect();
    if !kids.is_empty() {
        let refs: Vec<&Task> = kids.iter().collect();
        match mother_doing_plan(&refs) {
            MotherDoing::Stop(ids) => {
                for k in &ids {
                    app.update_task(*k, |x| x.pause());
                }
                app.toast(
                    &format!("Parou {} subtarefa(s)", ids.len()),
                    ToastKind::Info,
                );
            }
            MotherDoing::Start(k) => {
                app.update_task(k, |x| {
                    x.toggle_doing();
                });
                st.expanded.insert(id);
                st.selected = Some(k);
                if let Some(t) = app.tasks.iter().find(|t| t.id == k) {
                    app.toast(&format!("Fazendo agora: {}", t.title), ToastKind::Info);
                }
            }
            MotherDoing::Nothing => app.toast(
                "Nenhuma subtarefa pra começar (todas bloqueadas, em review ou feitas)",
                ToastKind::Info,
            ),
        }
        return;
    }
    let was_blocked = app.tasks.iter().any(|t| t.id == id && t.blocked());
    let mut on = false;
    app.update_task(id, |x| on = x.toggle_doing());
    if let Some(t) = app.tasks.iter().find(|t| t.id == id) {
        let msg = match (on, was_blocked) {
            (true, true) => "Desbloqueada e fazendo agora",
            (true, false) => "Fazendo agora",
            _ => "Parada",
        };
        app.toast(&format!("{msg}: {}", t.title), ToastKind::Info);
    }
}

/// Liga/desliga o bloqueio. Ao bloquear, abre o campo do motivo (com o motivo antigo, se tinha).
fn toggle_blocked(app: &mut App, st: &mut TasksState, t: &Task) {
    let mut on = false;
    app.update_task(t.id, |x| on = x.toggle_blocked());
    if on {
        begin_edit(st, t.id, Field::Reason, Field::Reason.initial(t));
    }
}

/// `x`: conclui ou reabre. Concluir uma mãe conclui as filhas abertas junto.
fn conclude(app: &mut App, id: Id) {
    let Some(t) = app.tasks.iter().find(|t| t.id == id).cloned() else {
        return;
    };
    let done = !t.done;
    app.update_task(id, |x| x.done = done);
    if done {
        let open: Vec<Id> = kids_of(&app.tasks, id)
            .into_iter()
            .filter(|k| !k.done)
            .map(|k| k.id)
            .collect();
        for k in &open {
            app.update_task(*k, |x| x.done = true);
        }
        if !open.is_empty() {
            app.toast(
                &format!(
                    "Concluída com {} subtarefa(s) aberta(s): {}",
                    open.len(),
                    t.title
                ),
                ToastKind::Info,
            );
        }
        // última filha: avisa que a mãe só falta concluir
        if let Some(p) = t.parent {
            let siblings = kids_of(&app.tasks, p);
            if siblings.iter().all(|k| k.done)
                && let Some(m) = app.tasks.iter().find(|m| m.id == p && !m.done)
            {
                let msg = format!("Tudo feito em {} · selecione e x conclui", m.title);
                app.toast(&msg, ToastKind::Ok);
            }
        }
    }
}

/// Liga/desliga o `review` (code review), com um aviso. Numa mãe com filhas o review é por filha.
fn toggle_review(app: &mut App, id: Id) {
    if app.tasks.iter().any(|k| k.parent == Some(id)) {
        app.toast(
            "A mãe segue as subtarefas: r numa subtarefa",
            ToastKind::Info,
        );
        return;
    }
    let mut on = false;
    app.update_task(id, |x| on = x.toggle_tag(TAG_REVIEW));
    if let Some(t) = app.tasks.iter().find(|t| t.id == id) {
        let msg = if on {
            "Em code review"
        } else {
            "Saiu do code review"
        };
        app.toast(&format!("{msg}: {}", t.title), ToastKind::Info);
    }
}

fn send_overdue_to_today(app: &mut App, today: NaiveDate) {
    let ids: Vec<Id> = app
        .tasks
        .iter()
        .filter(|t| !t.done && t.due.is_some_and(|d| d < today))
        .map(|t| t.id)
        .collect();
    for id in ids {
        app.update_task(id, |t| t.due = Some(today));
    }
}

/// Muda o dia. Sem data conta como hoje.
fn shift(app: &mut App, id: Id, days: i64, today: NaiveDate) {
    app.update_task(id, |t| {
        let base = t.due.map_or(today, |d| d.max(today - Duration::days(1)));
        t.due = Some(base + Duration::days(days));
    });
}

/// Apaga a tarefa e as filhas dela (o `u` traz tudo de volta).
fn remove(app: &mut App, st: &mut TasksState, id: Id) {
    let gone: Vec<Task> = app
        .tasks
        .iter()
        .filter(|t| t.id == id || t.parent == Some(id))
        .cloned()
        .collect();
    let Some(t) = gone.iter().find(|t| t.id == id) else {
        return;
    };
    let extra = if gone.len() > 1 {
        format!(" e {} subtarefa(s)", gone.len() - 1)
    } else {
        String::new()
    };
    app.toast(
        &format!("Apagada: {}{extra} (u desfaz)", t.title),
        ToastKind::Info,
    );
    for t in &gone {
        app.delete_task(t.id);
    }
    let mut gone = gone;
    gone.sort_by_key(|t| t.id != id); // a mãe primeiro: o aviso do `u` fala dela
    st.undo = gone;
}

/// Régua de duas semanas: clicar escolhe o dia da tarefa nova e rola até ele.
fn strip(app: &App, ui: &mut Ui, st: &mut TasksState, today: NaiveDate, theme: &Theme) {
    let chosen = parse_date(st.date.trim(), today);
    let w = ui.available_width();
    let cell_w = w / STRIP_DAYS as f32;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 44.0), Sense::hover());
    for i in 0..STRIP_DAYS {
        let d = today + Duration::days(i);
        let r = egui::Rect::from_min_size(
            rect.min + egui::vec2(i as f32 * cell_w, 0.0),
            egui::vec2(cell_w - 2.0, rect.height()),
        );
        let resp = ui.interact(r, ui.id().with(("dia", i)), Sense::click());
        let sel = chosen == Some(d);
        let count = app
            .tasks
            .iter()
            .filter(|t| !t.done && t.due == Some(d))
            .count();
        let p = ui.painter();
        if sel {
            p.rect_filled(r, theme.radius(), theme.accent);
        } else if resp.hovered() {
            p.rect_filled(r, theme.radius(), theme.bg3);
        }
        let ink = if sel { theme.bg } else { theme.ink };
        let dim = if sel { theme.bg } else { theme.dim };
        p.text(
            r.center_top() + egui::vec2(0.0, 5.0),
            egui::Align2::CENTER_TOP,
            weekday(d),
            FontId::monospace(10.5),
            dim,
        );
        p.text(
            r.center_top() + egui::vec2(0.0, 18.0),
            egui::Align2::CENTER_TOP,
            d.day().to_string(),
            FontId::monospace(14.0),
            ink,
        );
        if count > 0 {
            p.rect_filled(
                egui::Rect::from_center_size(
                    r.center_bottom() - egui::vec2(0.0, 3.0),
                    egui::vec2((count.min(6) * 4) as f32, 2.0),
                ),
                0.0,
                if sel { theme.bg } else { theme.accent_hi },
            );
        }
        if resp
            .on_hover_text("Escolhe o dia da tarefa nova (h / l)")
            .clicked()
        {
            st.date = d.format("%d/%m/%Y").to_string();
            st.scroll_to = Some(d);
            st.focus_input = true;
        }
    }
}

/// Data + tarefa, Enter cria e continua no campo.
fn composer(app: &mut App, ui: &mut Ui, st: &mut TasksState, today: NaiveDate, theme: &Theme) {
    let mut submit = false;
    ui.horizontal(|ui| {
        let date = ui.add(
            TextEdit::singleline(&mut st.date)
                .id(egui::Id::new("tarefa-data"))
                .hint_text("sem data")
                .desired_width(110.0)
                .margin(egui::vec2(8.0, 7.0)),
        );
        date.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Data"));
        let date =
            date.on_hover_text("hoje, amanhã, sex, 15/11, +3 · Tab vai pro título · Enter cria");
        let title = ui.add(
            TextEdit::singleline(&mut st.input)
                .id(egui::Id::new("tarefa-titulo"))
                .hint_text("o que precisa ser feito?  #tag  (Enter)")
                .desired_width(f32::INFINITY)
                .margin(egui::vec2(8.0, 7.0)),
        );
        title.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Nova tarefa")
        });
        let title = title.on_hover_text(
            "n escreve · #tag vira tag (#bloqueado fica vermelha, #review em code review) · Enter cria · Esc sai do campo",
        );
        if std::mem::take(&mut st.focus_input) {
            title.request_focus();
        }
        let enter = ui.input(|i| i.key_pressed(Key::Enter));
        if enter && (title.lost_focus() || date.lost_focus()) {
            submit = true;
        }
        if title.has_focus() || title.lost_focus() || date.has_focus() {
            ui.input_mut(|i| {
                if i.key_pressed(Key::Escape) {
                    st.focus_input = false;
                }
            });
        }
    });
    let typed = st.date.trim();
    let resolved = parse_date(typed, today);
    let hint = if typed.is_empty() {
        "sem data · hoje, amanhã, sex, 15/11, +3".to_string()
    } else {
        match resolved {
            Some(d) => day_title(d, today),
            None => "data não entendida: hoje, amanhã, sex, 15/11, +3".to_string(),
        }
    };
    ui.label(
        RichText::new(hint)
            .small()
            .color(if typed.is_empty() || resolved.is_some() {
                theme.faint
            } else {
                theme.warn
            }),
    );
    if !submit {
        return;
    }
    let parsed = quickadd::parse(&st.input, today);
    if parsed.title.trim().is_empty() {
        st.focus_input = true;
        return;
    }
    if !typed.is_empty() && resolved.is_none() && parsed.due.is_none() {
        app.toast("Não entendi a data", ToastKind::Warn);
        return;
    }
    let mut t = Task::new(parsed.title);
    t.due = parsed.due.or(resolved);
    t.tags = parsed.tags;
    st.scroll_to = t.due;
    st.selected = Some(t.id);
    app.save_task(t);
    st.input.clear();
    st.focus_input = true;
}

fn list(app: &mut App, ui: &mut Ui, st: &mut TasksState, today: NaiveDate, theme: &Theme) {
    // o `&app.tasks` não pode ficar emprestado enquanto a linha mexe na tarefa
    let owned: Vec<(Group, Vec<Task>)> = groups(&app.tasks, today)
        .into_iter()
        .map(|(g, v)| (g, v.into_iter().cloned().collect()))
        .collect();
    for (group, tasks) in owned {
        let (title, color) = match &group {
            Group::Overdue => (format!("Atrasadas · {}", tasks.len()), theme.err),
            Group::Day(d) if *d == today => (day_title(*d, today), theme.accent_hi),
            Group::Day(d) => (day_title(*d, today), theme.ink),
            Group::Later => ("Mais tarde".to_string(), theme.dim),
            Group::NoDate | Group::Finished | Group::Status(_) | Group::Child => {
                ("Sem data".to_string(), theme.dim)
            }
        };
        ui.add_space(8.0);
        let header = ui.horizontal(|ui| {
            ui.label(RichText::new(&title).strong().color(color));
            if group == Group::Overdue
                && ui
                    .small_button("mandar tudo pra hoje")
                    .on_hover_text("Reagenda as atrasadas pra hoje (H)")
                    .clicked()
            {
                send_overdue_to_today(app, today);
            }
        });
        if let Group::Day(d) = group
            && st.scroll_to == Some(d)
        {
            header.response.scroll_to_me(Some(Align::TOP));
            st.scroll_to = None;
        }
        let r = header.response.rect;
        ui.painter().hline(
            r.left()..=ui.max_rect().right(),
            r.bottom() + 2.0,
            Stroke::new(1.0, theme.border),
        );
        ui.add_space(4.0);
        for t in &tasks {
            row(app, ui, st, t, &group, today, theme);
        }
    }
    let n = app.tasks.iter().filter(|t| t.done).count();
    if n > 0 {
        ui.add_space(12.0);
        if ui
            .add(
                egui::Button::new(RichText::new(format!("▸ Concluídas · {n}")).color(theme.dim))
                    .frame(false),
            )
            .on_hover_text("Ver as concluídas (c)")
            .clicked()
        {
            set_tab(st, Tab::Done);
        }
    }
    ui.add_space(24.0);
}

/// Subaba Backlog: os grupos de `backlog_groups`.
fn backlog_list(app: &mut App, ui: &mut Ui, st: &mut TasksState, today: NaiveDate, theme: &Theme) {
    let owned: Vec<(Group, Vec<Task>)> = backlog_groups(&app.tasks)
        .into_iter()
        .map(|(g, v)| (g, v.into_iter().cloned().collect()))
        .collect();
    for (group, tasks) in owned {
        let (title, color) = match group {
            Group::Status(Status::Doing) => ("Fazendo agora", theme.accent_hi),
            Group::Status(Status::Blocked) => ("Bloqueadas", theme.err),
            Group::Status(Status::Review) => ("Code review", theme.attention),
            Group::Status(Status::Paused) => ("Paradas (comecei e larguei)", theme.warn),
            _ => ("Não comecei", theme.dim),
        };
        ui.add_space(8.0);
        let header = ui.label(
            RichText::new(format!("{title} · {}", tasks.len()))
                .strong()
                .color(color),
        );
        let r = header.rect;
        ui.painter().hline(
            r.left()..=ui.max_rect().right(),
            r.bottom() + 2.0,
            Stroke::new(1.0, theme.border),
        );
        ui.add_space(4.0);
        if tasks.is_empty() {
            ui.label(
                RichText::new(
                    "Nada agora. Selecione uma tarefa (ou subtarefa) e aperte f pra começar.",
                )
                .small()
                .color(theme.dim),
            );
        }
        for t in &tasks {
            row(app, ui, st, t, &group, today, theme);
        }
    }
    ui.add_space(24.0);
}

/// Contadores no topo da subaba Concluídas.
fn done_summary(app: &App, ui: &mut Ui, today: NaiveDate, theme: &Theme) {
    let week = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let month = today.with_day(1).unwrap_or(today);
    ui.horizontal(|ui| {
        for (label, n) in [
            ("hoje", done_since(&app.tasks, today)),
            ("nesta semana", done_since(&app.tasks, week)),
            ("neste mês", done_since(&app.tasks, month)),
            ("no total", app.tasks.iter().filter(|t| t.done).count()),
        ] {
            ui.label(RichText::new(n.to_string()).strong().color(theme.accent_hi));
            ui.label(RichText::new(label).color(theme.dim));
            ui.add_space(14.0);
        }
    });
    ui.label(
        RichText::new("x reabre · e edita · d apaga · c volta pras em andamento")
            .small()
            .color(theme.faint),
    );
    ui.add_space(6.0);
}

/// Concluídas por dia de conclusão, a mais recente em cima.
fn done_list(app: &mut App, ui: &mut Ui, st: &mut TasksState, today: NaiveDate, theme: &Theme) {
    let owned: Vec<(NaiveDate, Vec<Task>)> = done_groups(&app.tasks)
        .into_iter()
        .map(|(d, v)| (d, v.into_iter().cloned().collect()))
        .collect();
    if owned.is_empty() {
        ui.add_space(20.0);
        ui.label(RichText::new("Nada concluído ainda.").color(theme.dim));
        return;
    }
    for (day, tasks) in owned {
        let title = match (today - day).num_days() {
            0 => format!("Hoje · {} {} {}", weekday(day), day.day(), month(day)),
            1 => format!("Ontem · {} {} {}", weekday(day), day.day(), month(day)),
            _ => format!("{} {} {}", weekday(day), day.day(), month(day)),
        };
        ui.add_space(8.0);
        let header = ui.label(
            RichText::new(format!("{title} · {}", tasks.len()))
                .strong()
                .color(if day == today {
                    theme.accent_hi
                } else {
                    theme.ink
                }),
        );
        let r = header.rect;
        ui.painter().hline(
            r.left()..=ui.max_rect().right(),
            r.bottom() + 2.0,
            Stroke::new(1.0, theme.border),
        );
        ui.add_space(4.0);
        for t in &tasks {
            task_row(app, ui, st, t, &[], &Group::Finished, today, theme);
        }
    }
    ui.add_space(24.0);
}

const ROW_H: f32 = 26.0;
const NOTE_H: f32 = 16.0;
const ROW_KEYS: &str = "f começa/para · F não comecei · x conclui · e edita · t tags · b bloqueia · B motivo · r code review · m descrição · s subtarefas · S nova subtarefa · J K sobe/desce · Home End topo/fim · < > muda o dia · 1 2 3 0 hoje/amanhã/semana/sem data · d apaga";

/// Chip desenhado direto no painter, alinhado pela direita em `right`. Devolve a largura.
fn paint_chip(ui: &Ui, right: f32, cy: f32, text: &str, color: Color32, theme: &Theme) -> f32 {
    let g = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::proportional(11.0), color);
    let size = g.size() + egui::vec2(12.0, 4.0);
    let r = egui::Rect::from_min_size(egui::pos2(right - size.x, cy - size.y / 2.0), size);
    let radius = if theme.radius == 0 { 0.0 } else { 99.0 };
    ui.painter().rect(
        r,
        radius,
        color.gamma_multiply(0.14),
        Stroke::new(1.0, color.gamma_multiply(0.45)),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(r.min + egui::vec2(6.0, 2.0), g, color);
    size.x
}

/// A linha da mãe e, se estiver aberta, as filhas embaixo (cada uma uma linha de tarefa) e o
/// campo de nova subtarefa.
fn row(
    app: &mut App,
    ui: &mut Ui,
    st: &mut TasksState,
    t: &Task,
    group: &Group,
    today: NaiveDate,
    theme: &Theme,
) {
    let kids: Vec<Task> = kids_of(&app.tasks, t.id).into_iter().cloned().collect();
    task_row(app, ui, st, t, &kids, group, today, theme);
    if st.expanded.contains(&t.id) {
        for k in &kids {
            task_row(app, ui, st, k, &[], &Group::Child, today, theme);
        }
        if !t.done {
            sub_composer(app, ui, st, t, kids.len(), today, theme);
        }
        ui.add_space(4.0);
    }
}

const SUB_H: f32 = 22.0;
const SUB_INDENT: f32 = 26.0;

/// "+ subtarefa": Enter cria uma filha (aceita `@data` e `#tag`) e continua no campo.
fn sub_composer(
    app: &mut App,
    ui: &mut Ui,
    st: &mut TasksState,
    t: &Task,
    n_kids: usize,
    today: NaiveDate,
    theme: &Theme,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, SUB_H + 4.0), Sense::hover());
    ui.painter().vline(
        rect.left() + 11.0,
        rect.top()..=rect.center().y,
        Stroke::new(1.0, theme.border),
    );
    let field = egui::Rect::from_min_max(
        egui::pos2(rect.left() + SUB_INDENT, rect.top() + 1.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 1.0),
    );
    let mut c = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(field)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let text = st.sub_input.entry(t.id).or_default();
    let r = c.add(
        TextEdit::singleline(text)
            .id(egui::Id::new(("nova-subtarefa", t.id)))
            .hint_text("+ subtarefa  (Enter cria · Esc sai)")
            .desired_width(f32::INFINITY)
            .margin(egui::vec2(6.0, 3.0)),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "Nova subtarefa"));
    let r = r.on_hover_text(
        "Nova subtarefa (S): Enter cria e continua no campo · @data e #tag valem · Esc sai",
    );
    if st.focus_sub == Some(t.id) {
        st.focus_sub = None;
        r.request_focus();
    }
    let enter = c.input(|i| i.key_pressed(Key::Enter));
    if r.lost_focus() && enter {
        let parsed = quickadd::parse(&std::mem::take(text), today);
        if !parsed.title.trim().is_empty() {
            let mut k = Task::child_of(t.id, parsed.title.trim());
            k.due = parsed.due;
            k.tags = parsed.tags;
            k.rank = n_kids as f64;
            st.selected = Some(k.id);
            app.save_task(k);
        }
        r.request_focus();
    }
}

#[allow(clippy::too_many_arguments)]
fn task_row(
    app: &mut App,
    ui: &mut Ui,
    st: &mut TasksState,
    t: &Task,
    kids: &[Task],
    group: &Group,
    today: NaiveDate,
    theme: &Theme,
) {
    let child = *group == Group::Child;
    let kid_refs: Vec<&Task> = kids.iter().collect();
    let has_kids = !kids.is_empty();
    let status = derived_status(t, &kid_refs);
    let selected = st.selected == Some(t.id);
    let blocked = status == Status::Blocked;
    // bloqueada ganha: a cor de review só aparece quando não está bloqueada
    let review = status == Status::Review;
    let editing = st
        .editing
        .as_ref()
        .filter(|(id, _, _)| *id == t.id)
        .map(|(_, f, _)| *f);
    let notes = t.notes.trim();
    // segunda linha: resumo das filhas, motivo do bloqueio, ou a descrição
    let second: Option<(String, Color32)> = if t.done {
        None
    } else {
        let reasons = blocked_reasons(t, &kid_refs);
        let mut parts: Vec<String> = Vec::new();
        if has_kids {
            let sum = kids_summary(&kid_refs);
            if !sum.is_empty() {
                parts.push(sum);
            }
        }
        let show_reason = blocked || (t.blocked() && !t.reason.trim().is_empty());
        if show_reason && editing != Some(Field::Reason) {
            if reasons.is_empty() {
                parts.push("bloqueada sem motivo · B escreve".into());
            } else {
                parts.push(format!("motivo: {}", reasons.join("; ")));
            }
        } else if !notes.is_empty() && editing != Some(Field::Notes) {
            parts.push(notes.replace('\n', " "));
        }
        let color = if blocked {
            theme.err.gamma_multiply(0.8)
        } else {
            theme.dim
        };
        (!parts.is_empty()).then(|| (parts.join(" — "), color))
    };
    let full_width = ui.available_width();
    let indent = if child { SUB_INDENT } else { 0.0 };
    let height = ROW_H + if second.is_some() { NOTE_H } else { 0.0 };
    let (outer, resp) = ui.allocate_exact_size(egui::vec2(full_width, height), Sense::click());
    if child {
        // guia vertical ligando à mãe
        ui.painter().vline(
            outer.left() + 11.0,
            outer.y_range(),
            Stroke::new(1.0, theme.border),
        );
    }
    let rect = egui::Rect::from_min_max(outer.min + egui::vec2(indent, 0.0), outer.max);
    let width = rect.width();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &t.title));
    let line = egui::Rect::from_min_size(rect.min, egui::vec2(width, ROW_H));
    if selected {
        ui.painter().rect_filled(rect, theme.radius(), theme.bg3);
        resp.scroll_to_me(None);
    } else if blocked {
        ui.painter()
            .rect_filled(rect, theme.radius(), theme.err.gamma_multiply(0.08));
    } else if review {
        ui.painter()
            .rect_filled(rect, theme.radius(), theme.attention.gamma_multiply(0.08));
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, theme.radius(), theme.bg2);
    }
    if blocked || review {
        // faixa à esquerda: vermelha (bloqueada) ou da cor de atenção (code review)
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, egui::vec2(3.0, rect.height())),
            0.0,
            if blocked { theme.err } else { theme.attention },
        );
    }

    // o círculo de concluir (quadrado nas filhas)
    let center = line.left_center() + egui::vec2(11.0, 0.0);
    let hit = egui::Rect::from_center_size(center, egui::vec2(22.0, 26.0));
    let check = ui.interact(hit, ui.id().with(("check", t.id)), Sense::click());
    let ring = if check.hovered() {
        theme.accent_hi
    } else if status == Status::AllDone {
        theme.ok
    } else if blocked {
        theme.err
    } else if review {
        theme.attention
    } else {
        theme.dim
    };
    if child {
        let r = egui::Rect::from_center_size(center, egui::vec2(11.0, 11.0));
        ui.painter()
            .rect_stroke(r, 2.0, Stroke::new(1.2, ring), egui::StrokeKind::Inside);
        if t.done {
            ui.painter().rect_filled(r.shrink(2.5), 1.0, theme.accent);
        }
    } else {
        ui.painter()
            .circle_stroke(center, 6.0, Stroke::new(1.3, ring));
        if t.done {
            ui.painter().circle_filled(center, 4.0, theme.accent);
        }
    }
    let check_tip = if t.done {
        "Reabrir (x)"
    } else if has_kids && status != Status::AllDone {
        "Concluir (x) · conclui as subtarefas abertas junto"
    } else {
        "Concluir (x)"
    };
    if check.on_hover_text(check_tip).clicked() {
        conclude(app, t.id);
        st.selected = Some(t.id);
    }

    // data à direita, quando o grupo não diz qual é
    let right = line.right() - 8.0;
    let mut title_right = right;
    if *group == Group::Finished
        && let Some(at) = t.finished_at()
    {
        let mut label = at.with_timezone(&Local).format("%H:%M").to_string();
        if let Some(d) = t.due {
            label = format!("era pra {} · {label}", due_label(d, today));
        }
        let g = ui
            .painter()
            .layout_no_wrap(label, FontId::proportional(11.5), theme.dim);
        title_right -= g.size().x + 10.0;
        ui.painter().galley(
            egui::pos2(right - g.size().x, line.center().y - g.size().y / 2.0),
            g,
            theme.dim,
        );
    } else if !matches!(group, Group::Day(_))
        && let Some(d) = t.due
    {
        let label = due_label(d, today);
        let color = if d < today && !t.done {
            theme.err
        } else {
            theme.dim
        };
        let g = ui
            .painter()
            .layout_no_wrap(label, FontId::proportional(11.5), color);
        title_right -= g.size().x + 10.0;
        ui.painter().galley(
            egui::pos2(right - g.size().x, line.center().y - g.size().y / 2.0),
            g,
            color,
        );
    }
    if first_url(&t.title).is_some() {
        title_right -= 18.0;
        let c = egui::pos2(title_right + 8.0, line.center().y);
        let hit = egui::Rect::from_center_size(c, egui::vec2(18.0, 22.0));
        let link = ui.interact(hit, ui.id().with(("link", t.id)), Sense::click());
        ui.painter().text(
            c,
            egui::Align2::CENTER_CENTER,
            super::widgets::I_LINK,
            FontId::monospace(11.0),
            if link.hovered() {
                theme.accent_hi
            } else {
                theme.dim
            },
        );
        if link.on_hover_text("Abrir o link (o)").clicked()
            && let Some(u) = first_url(&t.title)
        {
            let _ = open::that_detached(u);
        }
    }

    // filhas: "⏵ 2/6" abre/fecha; sem nenhuma, um "+ sub" discreto quando passa o mouse
    let open = st.expanded.contains(&t.id);
    let can_expand = !child && *group != Group::Finished;
    let (sub_done, sub_total) = progress(&kid_refs);
    let sub_chip = if !can_expand {
        None
    } else if sub_total > 0 {
        let arrow = if open { "⏷" } else { "⏵" };
        let color = if sub_done == sub_total {
            theme.ok
        } else {
            theme.dim
        };
        Some((format!("{arrow} {sub_done}/{sub_total}"), color))
    } else if !t.done && (resp.hovered() || selected || open) {
        Some(("+ sub".to_string(), theme.faint))
    } else {
        None
    };
    if let Some((label, color)) = sub_chip
        && title_right - rect.left() >= 160.0
    {
        let w = paint_chip(ui, title_right - 4.0, line.center().y, &label, color, theme);
        let hit = egui::Rect::from_min_max(
            egui::pos2(title_right - 4.0 - w, line.top()),
            egui::pos2(title_right - 4.0, line.bottom()),
        );
        title_right -= w + 4.0;
        let chip = ui.interact(hit, ui.id().with(("subs", t.id)), Sense::click());
        let tip = if open {
            "Fechar as subtarefas (s)"
        } else {
            "Abrir as subtarefas (s) · S escreve uma nova"
        };
        if chip.on_hover_text(tip).clicked() {
            st.selected = Some(t.id);
            toggle_expanded(st, t, has_kids);
        }
    }

    // status: fazendo / parada há quanto tempo, tudo feito, e o derivado da mãe
    if !t.done {
        let since = std::iter::once(t)
            .chain(kids.iter().filter(|k| !k.done))
            .filter_map(|k| k.doing_since)
            .min();
        let paused = std::iter::once(t)
            .chain(kids.iter())
            .filter_map(|k| k.paused_at)
            .max();
        let chip = match status {
            Status::AllDone => Some(("✓ tudo feito · x conclui".to_string(), theme.ok)),
            Status::Doing => Some((
                since.map_or("▶ fazendo".to_string(), |at| {
                    format!("▶ fazendo · {}", ago(at))
                }),
                theme.accent_hi,
            )),
            Status::Paused => Some((
                paused.map_or("⏸ parada".to_string(), |at| {
                    format!("⏸ parada há {}", ago(at))
                }),
                theme.warn,
            )),
            // a mãe não tem a tag: o chip diz de onde veio
            Status::Blocked if !t.blocked() => Some(("bloqueada".to_string(), theme.err)),
            Status::Review if !t.in_review() => Some(("code review".to_string(), theme.attention)),
            _ => None,
        };
        if let Some((label, color)) = chip
            && title_right - rect.left() >= 200.0
        {
            title_right -=
                paint_chip(ui, title_right - 4.0, line.center().y, &label, color, theme) + 4.0;
        }
    }

    // tags, da direita pra esquerda; `review` e `bloqueado` (vermelho) sempre mais perto do título
    if editing != Some(Field::Tags) {
        let special = |g: &String| g == TAG_BLOCKED || g == TAG_REVIEW;
        let mut tags: Vec<&String> = t.tags.iter().filter(|g| !special(g)).collect();
        tags.reverse();
        for s in [TAG_REVIEW, TAG_BLOCKED] {
            if let Some(g) = t.tags.iter().find(|g| *g == s) {
                tags.push(g);
            }
        }
        for g in tags {
            // não deixa as tags comerem o título todo
            if title_right - rect.left() < 160.0 {
                break;
            }
            let color = if g == TAG_BLOCKED && !t.done {
                theme.err
            } else if g == TAG_REVIEW && !t.done {
                theme.attention
            } else if t.done {
                theme.faint
            } else {
                theme.accent_hi
            };
            title_right -= paint_chip(
                ui,
                title_right - 4.0,
                line.center().y,
                &format!("#{g}"),
                color,
                theme,
            ) + 4.0;
        }
    }

    let text_rect = egui::Rect::from_min_max(
        egui::pos2(line.left() + 26.0, line.top()),
        egui::pos2(title_right - 4.0, line.bottom()),
    );
    if let Some(f) = editing.filter(|f| matches!(f, Field::Title | Field::Tags)) {
        edit(app, ui, st, t.id, f, text_rect, theme);
    } else {
        let color: Color32 = if t.done {
            theme.faint
        } else if blocked {
            theme.err
        } else {
            theme.ink
        };
        // nas Concluídas a filha diz de quem é
        let title = match t.parent.filter(|_| *group == Group::Finished) {
            Some(p) => match app.tasks.iter().find(|m| m.id == p) {
                Some(m) => format!("{} › {}", m.title, t.title),
                None => t.title.clone(),
            },
            None => t.title.clone(),
        };
        let mut text = RichText::new(title).color(color);
        if t.done {
            text = text.strikethrough();
        }
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        c.add(egui::Label::new(text).truncate().selectable(false));
    }

    // segunda linha: resumo das filhas / motivo / descrição, ou o campo de editar motivo/descrição
    let second_rect = egui::Rect::from_min_max(
        egui::pos2(line.left() + 26.0, line.bottom() - 4.0),
        egui::pos2(right, rect.bottom().max(line.bottom() + NOTE_H - 4.0)),
    );
    if let Some(f) = editing.filter(|f| matches!(f, Field::Notes | Field::Reason)) {
        // o campo vai na linha do título, que tem mais espaço
        edit(app, ui, st, t.id, f, text_rect, theme);
    } else if let Some((label, color)) = &second {
        let mut c = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(second_rect)
                .layout(Layout::left_to_right(Align::Min)),
        );
        c.add(
            egui::Label::new(RichText::new(label).small().color(*color))
                .truncate()
                .selectable(false),
        );
    }

    if resp.clicked() {
        st.selected = Some(t.id);
    }
    if resp.double_clicked() {
        start_edit(st, t, Field::Title);
    }
    let mut tip = t.title.clone();
    if let Some((label, _)) = &second {
        tip.push_str(&format!("\n\n{}", super::widgets::truncate(label, 600)));
    }
    if !notes.is_empty() && second.as_ref().is_none_or(|(l, _)| !l.contains(notes)) {
        tip.push_str(&format!("\n\n{}", super::widgets::truncate(notes, 600)));
    }
    tip.push_str(&format!("\n\nstatus: {}\n{ROW_KEYS}", status.label()));
    let resp = resp.on_hover_text(tip);
    resp.context_menu(|ui| {
        for (label, due) in [
            ("Hoje  (1)", Some(today)),
            ("Amanhã  (2)", Some(today + Duration::days(1))),
            ("Daqui a uma semana  (3)", Some(today + Duration::days(7))),
            ("Sem data  (0)", None),
        ] {
            if ui.button(label).clicked() {
                app.update_task(t.id, |x| x.due = due);
                ui.close();
            }
        }
        ui.separator();
        for (label, mv) in [
            ("Mover pro topo  (Home)", Move::Top),
            ("Subir  (Shift+K)", Move::Up),
            ("Descer  (Shift+J)", Move::Down),
            ("Mover pro fim  (End)", Move::Bottom),
        ] {
            if ui.button(label).clicked() {
                reorder(app, t.id, mv);
                ui.close();
            }
        }
        ui.separator();
        if !t.done {
            let label = if has_kids {
                match mother_doing_plan(&kid_refs) {
                    MotherDoing::Stop(_) => "Parar as subtarefas  (f)",
                    _ => "Começar a próxima subtarefa  (f)",
                }
            } else if t.doing_since.is_some() {
                "Parar  (f)"
            } else {
                "Começar a fazer  (f)"
            };
            if ui.button(label).clicked() {
                toggle_doing(app, st, t.id);
                ui.close();
            }
            if !has_kids
                && t.stage() != Stage::Todo
                && ui.button("Voltar pra não comecei  (Shift+F)").clicked()
            {
                app.update_task(t.id, |x| x.reset_stage());
                ui.close();
            }
            ui.separator();
        }
        if ui.button("Editar  (e)").clicked() {
            start_edit(st, t, Field::Title);
            ui.close();
        }
        if ui.button("Tags  (t)").clicked() {
            start_edit(st, t, Field::Tags);
            ui.close();
        }
        let block_label = if t.blocked() {
            "Desbloquear  (b)"
        } else {
            "Bloquear com motivo  (b)"
        };
        if ui
            .button(RichText::new(block_label).color(theme.err))
            .clicked()
        {
            toggle_blocked(app, st, t);
            ui.close();
        }
        if t.blocked() && ui.button("Motivo do bloqueio  (Shift+B)").clicked() {
            start_edit(st, t, Field::Reason);
            ui.close();
        }
        if !has_kids {
            let review_label = if t.in_review() {
                "Tirar do code review  (r)"
            } else {
                "Mandar pra code review  (r)"
            };
            if ui
                .button(RichText::new(review_label).color(theme.attention))
                .clicked()
            {
                toggle_review(app, t.id);
                ui.close();
            }
        }
        if ui.button("Descrição  (m)").clicked() {
            start_edit(st, t, Field::Notes);
            ui.close();
        }
        if !child && *group != Group::Finished {
            ui.separator();
            let sub_label = if st.expanded.contains(&t.id) {
                "Fechar subtarefas  (s)"
            } else {
                "Subtarefas  (s)"
            };
            if ui.button(sub_label).clicked() {
                toggle_expanded(st, t, has_kids);
                ui.close();
            }
            if !t.done && ui.button("Nova subtarefa  (Shift+S)").clicked() {
                st.expanded.insert(t.id);
                st.focus_sub = Some(t.id);
                ui.close();
            }
        }
        ui.separator();
        let del = if has_kids {
            "Apagar com as subtarefas  (d)"
        } else {
            "Apagar  (d)"
        };
        if ui.button(RichText::new(del).color(theme.err)).clicked() {
            remove(app, st, t.id);
            ui.close();
        }
    });
}

fn edit(
    app: &mut App,
    ui: &mut Ui,
    st: &mut TasksState,
    id: Id,
    field: Field,
    rect: egui::Rect,
    theme: &Theme,
) {
    let Some((_, _, text)) = st.editing.as_mut() else {
        return;
    };
    let mut c = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    if !field.prefix().is_empty() {
        c.label(RichText::new(field.prefix()).small().color(theme.dim));
    }
    let r = c.add(
        TextEdit::singleline(text)
            .id(egui::Id::new(("editar-tarefa", id, field)))
            .hint_text(field.hint())
            .desired_width(f32::INFINITY),
    );
    // Foco só quando abre. Pedir todo frame roubava o foco de qualquer outro campo
    // (o de tarefa nova parava de aceitar digitação enquanto uma edição estava aberta).
    if std::mem::take(&mut st.edit_focus) {
        r.request_focus();
    }
    let enter = c.input(|i| i.key_pressed(Key::Enter));
    // Esc ou clicar fora cancela; Enter salva
    if r.lost_focus() && !enter {
        st.editing = None;
    } else if r.lost_focus() && enter {
        let value = text.trim().to_string();
        match field {
            Field::Title if !value.is_empty() => app.update_task(id, |t| t.title = value),
            Field::Title => {}
            Field::Tags => {
                let tags = parse_tags(&value);
                app.update_task(id, |t| t.tags = tags);
            }
            Field::Notes => app.update_task(id, |t| t.notes = value),
            Field::Reason => app.update_task(id, |t| t.reason = value),
        }
        st.editing = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, d).unwrap()
    }

    fn task(title: &str, due: Option<NaiveDate>) -> Task {
        let mut t = Task::new(title);
        t.due = due;
        t
    }

    #[test]
    fn agrupa_como_o_proximos_do_todoist() {
        let today = day(10);
        let tasks = vec![
            task("atrasada", Some(day(1))),
            task("hoje", Some(day(10))),
            task("amanha", Some(day(11))),
            task("longe", Some(day(28))),
            task("solta", None),
        ];
        let g = groups(&tasks, today);
        assert_eq!(g[0].0, Group::Overdue);
        assert_eq!(g[0].1[0].title, "atrasada");
        assert_eq!(g[1].0, Group::Day(today));
        assert_eq!(g[1].1[0].title, "hoje");
        assert_eq!(g[2].1[0].title, "amanha");
        // dias vazios aparecem, dá pra ver a semana
        assert_eq!(g[3].0, Group::Day(day(12)));
        assert!(g[3].1.is_empty());
        assert_eq!(g[8].0, Group::Later);
        assert_eq!(g[9].0, Group::NoDate);
        assert_eq!(due_now(&tasks, today), 2);
    }

    #[test]
    fn backlog_separa_fazendo_parada_e_nao_comecei() {
        let mut a = task("a", None);
        let mut b = task("b", None);
        let c = task("c", Some(day(10)));
        let mut d = task("d", None);
        assert!(a.toggle_doing());
        assert!(b.toggle_doing());
        assert!(!b.toggle_doing());
        d.toggle_blocked();
        let mut e = task("e", None);
        e.toggle_tag(TAG_REVIEW);
        let v = vec![a.clone(), b, c, d, e];
        let g = backlog_groups(&v);
        let names = |i: usize| g[i].1.iter().map(|t| t.title.as_str()).collect::<Vec<_>>();
        // Fazendo agora · Não comecei · Paradas · Code review · Bloqueadas
        assert_eq!(g[0].0, Group::Status(Status::Doing));
        assert_eq!(names(0), ["a"]);
        assert_eq!(g[1].0, Group::Status(Status::Todo));
        assert_eq!(names(1), ["c"]);
        assert_eq!(g[2].0, Group::Status(Status::Paused));
        assert_eq!(names(2), ["b"]);
        assert_eq!(g[3].0, Group::Status(Status::Review));
        assert_eq!(names(3), ["e"]);
        assert_eq!(g[4].0, Group::Status(Status::Blocked));
        assert_eq!(names(4), ["d"]);
        // concluir tira do backlog
        a.done = true;
        a.touch();
        assert_eq!(a.stage(), Stage::Todo);
    }

    /// Só as mães aparecem; a seção vem do status derivado das filhas.
    #[test]
    fn backlog_mostra_so_as_maes_pelo_status_das_filhas() {
        let seguro = task("Seguro", Some(day(10)));
        let mut wallet = Task::child_of(seguro.id, "Subir Pr Wallet");
        wallet.toggle_blocked();
        let mut app_ = Task::child_of(seguro.id, "Subir App");
        app_.toggle_doing();
        let motor = task("Motor", None);
        let mut m1 = Task::child_of(motor.id, "Estudar v2");
        m1.toggle_blocked();
        let pronta = task("Pronta", None);
        let mut p1 = Task::child_of(pronta.id, "única");
        p1.done = true;
        let v = vec![
            seguro.clone(),
            wallet,
            app_,
            motor.clone(),
            m1,
            pronta.clone(),
            p1,
        ];
        let g = backlog_groups(&v);
        let ids = |i: usize| g[i].1.iter().map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(g[0].0, Group::Status(Status::Doing));
        // tudo feito fica em "fazendo agora", antes (só falta concluir)
        assert_eq!(ids(0), [pronta.id, seguro.id]);
        assert_eq!(g[1].0, Group::Status(Status::Blocked));
        assert_eq!(ids(1), [motor.id]);
        // na lista por dia, também só as mães
        let day_ids: Vec<Id> = groups(&v, day(10))
            .iter()
            .flat_map(|(_, t)| t.iter().map(|t| t.id))
            .collect();
        assert_eq!(day_ids.len(), 3);
        let st = root_statuses(&v);
        assert_eq!(st.len(), 3);
    }

    #[test]
    fn f_na_mae_para_as_filhas_ou_comeca_a_proxima() {
        let p = task("p", None);
        let mut a = Task::child_of(p.id, "a");
        a.toggle_blocked();
        let mut b = Task::child_of(p.id, "b");
        b.toggle_tag(TAG_REVIEW);
        let c = Task::child_of(p.id, "c");
        assert_eq!(mother_doing_plan(&[&a, &b, &c]), MotherDoing::Start(c.id));
        let mut c2 = c.clone();
        c2.toggle_doing();
        assert_eq!(
            mother_doing_plan(&[&a, &b, &c2]),
            MotherDoing::Stop(vec![c.id])
        );
        assert_eq!(mother_doing_plan(&[&a, &b]), MotherDoing::Nothing);
    }

    #[test]
    fn concluida_sai_dos_grupos() {
        let mut t = task("x", Some(day(10)));
        t.done = true;
        let v = vec![t];
        assert!(groups(&v, day(10)).iter().all(|(_, g)| g.is_empty()));
        assert_eq!(due_now(&v, day(10)), 0);
    }

    #[test]
    fn concluida_guarda_a_hora_e_reabrir_esquece() {
        let mut t = task("x", None);
        t.done = true;
        t.touch();
        assert!(t.done_at.is_some());
        let v = vec![t.clone()];
        assert_eq!(done_groups(&v).len(), 1);
        assert_eq!(done_since(&v, Local::now().date_naive()), 1);
        t.done = false;
        t.touch();
        assert_eq!(t.done_at, None);
        assert_eq!(t.finished_at(), None);
    }

    #[test]
    fn j_k_reordena_dentro_do_dia() {
        let today = day(10);
        let mut tasks = vec![
            task("a", Some(today)),
            task("b", Some(today)),
            task("c", Some(today)),
            task("outro dia", Some(day(11))),
        ];
        for (i, t) in tasks.iter_mut().enumerate() {
            t.created_at += Duration::seconds(i as i64);
        }
        let c = tasks[2].id;
        for (id, r) in reordered(&tasks, c, Move::Up) {
            tasks.iter_mut().find(|t| t.id == id).unwrap().rank = r;
        }
        let titles: Vec<&str> = groups(&tasks, today)[0]
            .1
            .iter()
            .map(|t| t.title.as_str())
            .collect();
        assert_eq!(titles, ["a", "c", "b"]);
        // já no topo do dia: não mexe
        let a = tasks[0].id;
        assert!(reordered(&tasks, a, Move::Up).is_empty());
        // b (último) vai pro topo; a e c descem uma casa
        let b = tasks[1].id;
        for (id, r) in reordered(&tasks, b, Move::Top) {
            tasks.iter_mut().find(|t| t.id == id).unwrap().rank = r;
        }
        let titles: Vec<&str> = groups(&tasks, today)[0]
            .1
            .iter()
            .map(|t| t.title.as_str())
            .collect();
        assert_eq!(titles, ["b", "a", "c"]);
        assert!(reordered(&tasks, b, Move::Top).is_empty());
        let a = tasks[0].id;
        for (id, r) in reordered(&tasks, a, Move::Bottom) {
            tasks.iter_mut().find(|t| t.id == id).unwrap().rank = r;
        }
        let titles: Vec<&str> = groups(&tasks, today)[0]
            .1
            .iter()
            .map(|t| t.title.as_str())
            .collect();
        assert_eq!(titles, ["b", "c", "a"]);
    }

    #[test]
    fn subtarefas_entram_no_cursor_so_quando_abertas() {
        let a = task("a", None);
        let mut um = Task::child_of(a.id, "um");
        um.rank = 0.0;
        let mut dois = Task::child_of(a.id, "dois");
        dois.rank = 1.0;
        let b = task("b", None);
        let v = vec![a.clone(), dois.clone(), um.clone(), b.clone()];
        let ids = || [a.id, b.id].into_iter();
        assert_eq!(cursors(ids(), &v, &HashSet::new()), [a.id, b.id]);
        let open = HashSet::from([a.id, b.id]);
        assert_eq!(cursors(ids(), &v, &open), [a.id, um.id, dois.id, b.id]);
        // abrir uma sem subtarefas já põe o foco no campo de criar
        let mut st = TasksState::default();
        toggle_expanded(&mut st, &b, false);
        assert_eq!(st.focus_sub, Some(b.id));
        toggle_expanded(&mut st, &a, true);
        assert!(st.expanded.contains(&a.id));
        // fechar com o cursor numa filha devolve o cursor pra mãe
        st.selected = Some(um.id);
        st.selected_parent = Some(a.id);
        toggle_expanded(&mut st, &a, true);
        assert!(!st.expanded.contains(&a.id));
        assert_eq!(st.selected, Some(a.id));
    }

    #[test]
    fn j_k_numa_filha_reordena_entre_as_irmas() {
        let p = task("p", Some(day(10)));
        let mut kids: Vec<Task> = ["a", "b", "c"]
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let mut k = Task::child_of(p.id, *n);
                k.rank = i as f64;
                k
            })
            .collect();
        let mut v = vec![p.clone(), task("outra mãe", Some(day(10)))];
        v.append(&mut kids);
        let c = v[4].id;
        let r = reordered(&v, c, Move::Top);
        assert_eq!(r.len(), 3, "só as irmãs, sem as mães do dia");
        for (id, rank) in r {
            v.iter_mut().find(|t| t.id == id).unwrap().rank = rank;
        }
        let order: Vec<&str> = kids_of(&v, p.id).iter().map(|t| t.title.as_str()).collect();
        assert_eq!(order, ["c", "a", "b"]);
    }

    #[test]
    fn tags_e_bloqueado() {
        let mut t = task("x", None);
        assert!(!t.blocked());
        assert!(t.toggle_tag("#Bloqueado"));
        assert!(t.blocked());
        assert!(!t.toggle_tag(TAG_BLOCKED));
        assert!(!t.blocked());
        assert_eq!(parse_tags("#Infra, api  #infra"), vec!["infra", "api"]);
        assert!(!t.in_review());
        assert!(t.toggle_tag("#Review"));
        assert!(t.in_review());
        assert!(!t.toggle_tag(TAG_REVIEW));
        assert!(!t.in_review());
        assert_eq!(
            Field::Tags.initial(&{
                t.tags = parse_tags("a b");
                t.clone()
            }),
            "#a #b "
        );
    }
}
