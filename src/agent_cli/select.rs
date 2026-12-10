//! A list to choose from with the arrow keys, drawn in the prompt's place on the full screen, as
//! Scramjet's selectors for `/resume`, `/fork`, `/model` and `/tree` are; those for `/resume`,
//! `/model` and `/tree` search as you type, `/resume`'s renames and deletes sessions, and
//! `/tree`'s filters its entries, folds their branches and labels them.

use super::banner::Opening;
pub(super) use super::drive::Routed;
use super::editor::terminal_size;
use super::fuzzy::{self, Haystack};
use super::keymap::{self, Binding};
use super::keys::Key;
use super::settings::scramjet_level;
use super::style::{self, Band, Style};
use super::text;
use super::tree::{Filter, View};
use scramjet::agent::{Choice, FRESH_MARK, Label, ModelOption, TYPE_SOMETHING};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Rows shown at once, as in Scramjet's selectors other than its tree.
pub(super) const VISIBLE: usize = 10;
/// The tree's filters' actions; `None`: cycling through them.
const TREE_FILTERS: [(Binding, Option<Filter>); 7] = [
    (Binding::TreeFilterDefault, Some(Filter::Default)),
    (Binding::TreeFilterNoTools, Some(Filter::NoTools)),
    (Binding::TreeFilterUserOnly, Some(Filter::UserOnly)),
    (Binding::TreeFilterLabeledOnly, Some(Filter::Labeled)),
    (Binding::TreeFilterAll, Some(Filter::All)),
    (Binding::TreeFilterCycleForward, None),
    (Binding::TreeFilterCycleBackward, None),
];
/// A list's hint: `↑↓ move · Enter {confirm}`, then `others`' keys, then `Esc {cancel}`.
pub(super) fn hint(confirm: &str, others: &[(Binding, &str)], cancel: &str) -> String {
    let others = (others.iter()).map(|&(binding, what)| keymap::part(&[binding], what));
    let first = [
        keymap::part(&[Binding::SelectUp, Binding::SelectDown], "move"),
        keymap::part(&[Binding::SelectConfirm], confirm),
    ];
    let last = keymap::part(&[Binding::SelectCancel], cancel);
    keymap::hint(first.into_iter().chain(others).chain([last]))
}

/// As `hint`, with Left and Right stepping the selected row's value (`Picker::stepping`).
pub(super) fn step_hint(confirm: &str, others: &[(Binding, &str)], cancel: &str) -> String {
    let others = (others.iter()).map(|&(binding, what)| keymap::part(&[binding], what));
    let arrows = keymap::keys(&[Binding::CursorLeft, Binding::CursorRight]);
    let (confirm, step) = match (keymap::keys(&[Binding::SelectConfirm]), arrows) {
        (Some(enter), Some(arrows)) if confirm == "change" => {
            (Some(format!("{enter} or {arrows} change")), None)
        }
        (enter, arrows) => (
            enter.map(|enter| format!("{enter} {confirm}")),
            arrows.map(|arrows| format!("{arrows} change")),
        ),
    };
    let first = [
        keymap::part(&[Binding::SelectUp, Binding::SelectDown], "move"),
        confirm,
        step,
    ];
    let last = keymap::part(&[Binding::SelectCancel], cancel);
    keymap::hint(first.into_iter().chain(others).chain([last]))
}

/// The index after `current` among `count` values, or before it with `back`, around the ends,
/// passing over those not `usable`; with no current value, the first or the last usable.
pub(super) fn stepped(
    current: Option<usize>,
    count: usize,
    back: bool,
    usable: impl Fn(usize) -> bool,
) -> Option<usize> {
    let start = match current {
        Some(at) => at,
        None if back => 0,
        None => count.checked_sub(1)?,
    };
    (1..=count)
        .map(|by| match back {
            true => (start + count * by - by) % count,
            false => (start + by) % count,
        })
        .find(|&index| usable(index))
}

fn tree_hint() -> String {
    let filters: Vec<_> = (TREE_FILTERS.iter())
        .filter_map(|&(binding, filter)| filter.map(|_| binding))
        .collect();
    let cycle = keymap::key(Binding::TreeFilterCycleForward);
    let filters = match (keymap::keys(&filters), cycle) {
        (Some(keys), Some(cycle)) => Some(format!("{keys} filters ({cycle} cycle)")),
        (keys, cycle) => keys.or(cycle).map(|keys| format!("{keys} filters")),
    };
    keymap::hint([
        keymap::part(&[Binding::SelectUp, Binding::SelectDown], "move"),
        keymap::part(&[Binding::CursorLeft, Binding::CursorRight], "page"),
        keymap::part(
            &[Binding::TreeFoldOrUp, Binding::TreeUnfoldOrDown],
            "fold/branch",
        ),
        keymap::part(&[Binding::SelectConfirm], "go back"),
        keymap::part(&[Binding::TreeSummarize], "summarize"),
        keymap::part(&[Binding::TreeSummarizeWithPrompt], "summarize with prompt"),
        keymap::part(&[Binding::TreeEditLabel], "label"),
        filters,
        keymap::part(&[Binding::TreeToggleLabelTimestamp], "label time"),
        keymap::part(&[Binding::SelectCancel], "cancel"),
    ])
}

fn confirm_delete() -> String {
    let keys = keymap::hint([
        keymap::part(&[Binding::SelectConfirm], "confirm"),
        keymap::part(&[Binding::SelectCancel], "cancel"),
    ]);
    format!("Delete session? {keys}")
}

/// Options shown at once in a question's list, as in Scramjet.
const QUESTION_VISIBLE: usize = 8;
/// Rows an option's label or description takes at most, as in Scramjet.
const OPTION_ROWS: usize = 4;
/// Rows the note under a list takes at most, enough for a long problem in `/settings`'
/// Installed with what Enter does about it.
const NOTE_ROWS: usize = 8;
const DESCRIPTION_INDENT: &str = "     ";

/// The columns a selector's row has, the mark after the current one included, as `lines` gives
/// them on the terminal.
fn row_width() -> usize {
    terminal_size().0.saturating_sub(1).max(8) - 2
}

fn question_visible(options: &[Choice]) -> usize {
    options.len().min(QUESTION_VISIBLE)
}

/// What a list's own keys ask for besides a row, as in Scramjet's session selector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    /// Ctrl+R.
    Rename,
    /// Ctrl+D, then Enter.
    Delete,
    /// `/scoped-models`' keys (`Picker::scoping`): Enter, Ctrl+A, Ctrl+X, Ctrl+P, Alt+Up,
    /// Alt+Down and Ctrl+S.
    Toggle,
    EnableAll,
    ClearAll,
    Provider,
    Earlier,
    Later,
    Save,
    /// `/sandbox`'s Ctrl+R.
    Reset,
    /// Left on a row whose value steps (`Picker::stepping`): the value before.
    Back,
    /// Right on such a row: the value after.
    Forward,
    /// Right or Enter on a closed chain's row (`Picker::folding`), Left or Enter on an open one,
    /// Left on one of its steps: the chain's row.
    Fold,
}

/// How the session list's keys ask to show it, as in Scramjet's session selector.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Toggle {
    /// Ctrl+S: the next order.
    Sort,
    /// Ctrl+N: only the named sessions, or all again.
    Named,
    /// Ctrl+P: with the sessions' paths, or without.
    Paths,
    /// Ctrl+X: chains of sessions in the next form.
    Chains,
}

/// A row's place in a list whose rows fold (`Picker::folding`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fold {
    None,
    Closed,
    Open,
    /// Under the open row at this index.
    In(usize),
}

/// Where a list was when one of its own keys ended it, so that it shows again there.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Spot {
    pub(super) query: String,
    /// The selected row's position among those shown.
    pub(super) position: usize,
    /// The rows shown, those matching the query.
    pub(super) shown: Vec<usize>,
}

/// The model a next step runs with and its effort, which Left/Right and Shift+Tab choose in its
/// list, as in Scramjet's selector, and whether it starts a fresh session, which Tab flips; on a
/// text step, which has none, Tab chooses it to edit before sending.
pub(super) struct Route {
    models: Vec<ModelOption>,
    /// The chosen model's index in `models`, and the session's.
    at: usize,
    current: usize,
    /// The effort set: the session's, until Shift+Tab chose one.
    effort: Option<String>,
    cycled: bool,
    /// Each row's fresh session (`fresh_sessions`); `None`: a text step, which has none.
    fresh: Vec<Option<bool>>,
    /// Tab chose the selected text step, to edit first.
    edit: bool,
}

impl Route {
    /// `models`, the session's at `current`, its effort `effort`.
    pub(super) fn new(models: Vec<ModelOption>, current: usize, effort: Option<String>) -> Self {
        let current = current.min(models.len().saturating_sub(1));
        Self {
            models,
            at: current,
            current,
            effort,
            cycled: false,
            fresh: Vec::new(),
            edit: false,
        }
    }

    /// Each row's fresh session, `None` for a row that cannot have one.
    pub(super) fn fresh_sessions(mut self, rows: Vec<Option<bool>>) -> Self {
        self.fresh = rows;
        self
    }

    fn routed(&self, row: usize) -> Routed {
        Routed {
            model: (self.at != self.current).then(|| self.models[self.at].reference()),
            effort: self.effort.clone().filter(|_| self.cycled),
            fresh: self.fresh.get(row).copied().flatten(),
            edit: self.edit,
        }
    }

    /// Takes Left, Right, Shift+Tab and, on `row`, Tab; whether it took `key`.
    fn key(&mut self, key: &Key, row: usize) -> bool {
        let count = self.models.len();
        match key {
            _ if !self.fresh.is_empty() && key.is(Binding::NextStepFresh) => {
                match self.fresh.get_mut(row) {
                    Some(Some(fresh)) => *fresh = !*fresh,
                    Some(None) => self.edit = true,
                    None => {}
                }
            }
            _ if count > 1 && key.is(Binding::CursorLeft) => {
                self.at = (self.at + count - 1) % count;
            }
            _ if count > 1 && key.is(Binding::CursorRight) => self.at = (self.at + 1) % count,
            _ if key.is(Binding::ThinkingCycle) => {
                let model = &self.models[self.at];
                if let Some(level) = model.next_effort(self.effort.as_deref()) {
                    (self.effort, self.cycled) = (Some(level), true);
                }
            }
            _ => return false,
        }
        true
    }

    /// The chosen model, when there are others, its effort and `row`'s session, with the keys
    /// that change them.
    fn lines(&self, row: usize) -> Vec<String> {
        let mut lines = self.model_lines();
        if let Some(fresh) = self.fresh.get(row) {
            let action = match fresh {
                Some(_) => "change",
                None => "edit first",
            };
            let flip = keymap::part(&[Binding::NextStepFresh], action)
                .map_or_else(String::new, |flip| format!(" · {flip}"));
            let session = if *fresh == Some(true) {
                "fresh"
            } else {
                "this one"
            };
            lines.push(format!("session: {session}{flip}"));
        }
        lines
    }

    fn model_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let Some(model) = self.models.get(self.at) else {
            return lines;
        };
        if self.models.len() > 1 {
            let name = match &model.name {
                Some(name) => format!("{name} ({})", model.reference()),
                None => model.reference(),
            };
            let change = keymap::part(&[Binding::CursorLeft, Binding::CursorRight], "change");
            let change = change.map_or_else(String::new, |change| format!(" · {change}"));
            lines.push(format!("model: {name}{change}"));
        }
        let effort = match model.effort(self.effort.as_deref()) {
            Some(level) => scramjet_level(&level).to_owned(),
            None if model.reasoning => "model default".to_owned(),
            None => "off".to_owned(),
        };
        let cycle = (model.next_effort(self.effort.as_deref()))
            .and_then(|_| keymap::part(&[Binding::ThinkingCycle], "cycle"))
            .map_or_else(String::new, |cycle| format!(" · {cycle}"));
        lines.push(format!("effort: {effort}{cycle}"));
        lines
    }

    /// Whether `row` starts a fresh session.
    fn is_fresh(&self, row: usize) -> bool {
        self.fresh.get(row) == Some(&Some(true))
    }
}

/// The answer of their own a user types in a question's last row (`Picker::typing`), and whether
/// the row is open for typing.
#[derive(Default)]
struct Field {
    text: String,
    open: bool,
}

/// What a key ended a list with.
#[derive(Debug, PartialEq)]
pub(super) enum Picked {
    /// The row chosen with Enter; `None`: cancelled.
    Row(Option<usize>),
    Act(Act, usize, Spot),
    /// One of the session list's keys (`Picker::acting`), whatever row is selected.
    Toggle(Toggle, Spot),
    /// Tab, in a list that shows one of two sets of rows (`Picker::tabbing`).
    Tab(Spot),
    /// More rows were read (`Picker::reading`), to show the list again with them.
    Read(Spot),
    /// Shift+L in `/tree`, to label the entry, an index into the tree's entries.
    Label(usize),
    /// Shift+S (`false`) or Shift+P (`true`, with the user's instructions) in `/tree`: go back to
    /// the entry, summarizing the branch left.
    Summarize(usize, bool),
    /// The row chosen with Enter in a list that is shown again after it (`Picker::placing`).
    Placed(usize, Spot),
    /// An answer typed in a question's last row (`Picker::typing`).
    Typed(String),
}

/// How `/tree` leaves the branch it goes back from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Summary {
    /// Enter: no summary.
    Skip,
    /// Shift+S: the default summary.
    Default,
    /// Shift+P: a summary with the instructions the user then gives.
    Instructed,
}

/// The entry chosen in `/tree`'s list, and how to leave the branch.
pub(super) type Chosen = (usize, Summary);

/// A list for a screen that draws it and passes it the keys; it returns the row chosen with
/// Enter, nothing when cancelled with Escape or Ctrl-C, or what one of its own keys asks for.
pub(super) struct Picker {
    list: List,
    shape: Shape,
    /// When a question's recommended option is chosen, unless `stop` is called first.
    deadline: Option<Instant>,
    /// Stays shown once answered, until the session shows another list or none.
    held: bool,
    /// Whether the session list's keys do (`acting`).
    acts: bool,
    /// Whether `/scoped-models`' keys do (`scoping`).
    scoping: bool,
    /// Keys that end the list with an action on the selected row (`keyed`).
    keys: Vec<(Binding, Act)>,
    /// Whether Tab ends the list (`tabbing`).
    tabs: bool,
    /// Whether Enter returns where the list was (`placing`).
    places: bool,
    /// Each row's fold (`folding`); empty: none fold.
    folds: Vec<Fold>,
    /// Said in place of the keys' hint until the next key: what a key did, or why it could not
    /// (`true`: a warning).
    status: Option<(String, bool)>,
    /// When `at` showed `status`, which on the session list (`acting`) goes after a while.
    status_at: Option<Instant>,
    /// Set once more rows are read (`reading`).
    reading: Option<Arc<AtomicBool>>,
    /// The rows whose value Left and Right step (`stepping`).
    steps: Vec<bool>,
    /// Shows a sample session, opening with this banner, in the conversation's place
    /// (`sampling`).
    sample: Option<Box<Opening>>,
}

/// How often a list waiting for more rows (`Picker::reading`) looks whether they are read.
const READ_CHECK: Duration = Duration::from_millis(50);

/// How long the session list's status shows without a key, as in Scramjet's session selector:
/// an info, then a warning.
const STATUS_SHOWN: [Duration; 2] = [Duration::from_secs(2), Duration::from_secs(3)];

/// The most lines a list's title and hint take.
const HINT_LINES: usize = 3;

enum Shape {
    /// A selector's rows, given at the width they take on the terminal when the list opens.
    Rows {
        title: String,
        hint: String,
        current: Option<usize>,
        rows: Vec<String>,
        /// Shown under the list for the selected row, when there is one for each row.
        notes: Vec<String>,
        /// The rows shown without a query, under tree lines (`threaded`); empty: `rows`.
        threaded: Vec<String>,
    },
    Question {
        title: String,
        options: Vec<Choice>,
        recommended: Option<usize>,
        /// A next step's model and effort (`routing`).
        route: Option<Route>,
        /// The answer typed in the last row (`typing`).
        field: Option<Field>,
        /// Muted rows under the options (`noted`).
        note: Vec<String>,
    },
    /// `/tree`'s entries, which its keys filter, search and fold, and the entry selected last,
    /// which the selection goes back to after a filter or a query that showed none.
    Tree(Box<View>, Option<usize>),
}

impl Picker {
    /// `title` over `count` rows, at most `visible` at once, `row(index, width)` giving each
    /// one's text in at most `width` columns, starting at `initial`; the `current` row is marked.
    pub(super) fn select(
        title: &str,
        visible: usize,
        count: usize,
        initial: usize,
        current: Option<usize>,
        row: impl Fn(usize, usize) -> String,
    ) -> Self {
        let list = List::new(count, initial, visible);
        Self::rows(title, list, current, row)
    }

    /// As `select`, with a line to type a query on, as Scramjet's session and model selectors
    /// have: the query shows only the rows whose `texts` match it, best first (see `fuzzy`), and
    /// `none` when no row does.
    pub(super) fn search(
        title: &str,
        visible: usize,
        texts: Vec<Haystack>,
        initial: usize,
        current: Option<usize>,
        none: &str,
        row: impl Fn(usize, usize) -> String,
    ) -> Self {
        let list = List::searching(texts, initial, visible, none);
        Self::rows(title, list, current, row)
    }

    /// As Scramjet's list for a question the model asks: each option's label with its
    /// description under it, at most `QUESTION_VISIBLE` options at once, framed with `title` and
    /// the keys to use.
    pub(super) fn question(title: &str, options: &[Choice], recommended: Option<usize>) -> Self {
        Self {
            list: List::new(
                options.len(),
                recommended.unwrap_or(0),
                question_visible(options),
            ),
            shape: Shape::Question {
                title: title.to_owned(),
                options: options.to_vec(),
                recommended,
                route: None,
                field: None,
                note: Vec::new(),
            },
            deadline: None,
            held: false,
            acts: false,
            scoping: false,
            keys: Vec::new(),
            tabs: false,
            places: false,
            folds: Vec::new(),
            status: None,
            status_at: None,
            reading: None,
            steps: Vec::new(),
            sample: None,
        }
    }

    /// Shows `note` muted under a question's options, a row for each of its lines.
    pub(super) fn noted(mut self, text: &str) -> Self {
        if let Shape::Question { note, .. } = &mut self.shape {
            *note = text.lines().map(str::to_owned).collect();
        }
        self
    }

    /// Ends a question's options with a row (`TYPE_SOMETHING`) where Enter or typing opens a field
    /// for an answer of the user's own, which Enter sends.
    pub(super) fn typing(mut self) -> Self {
        if let Shape::Question {
            options,
            recommended,
            field,
            ..
        } = &mut self.shape
        {
            options.push(Choice {
                label: TYPE_SOMETHING.to_owned(),
                description: None,
                value: TYPE_SOMETHING.to_owned(),
            });
            let visible = question_visible(options);
            self.list = List::new(options.len(), recommended.unwrap_or(0), visible);
            *field = Some(Field::default());
        }
        self
    }

    /// Scramjet's tree selector: the entries `view` shows, at most `visible` at once, from
    /// `initial` (an index into the tree's entries) or its nearest shown ancestor. It returns the
    /// entry chosen, as such an index.
    pub(super) fn tree(view: View, visible: usize, initial: Option<usize>) -> Self {
        let list = List::new(view.rows().len(), view.row_of(initial), visible);
        Self {
            list,
            shape: Shape::Tree(Box::new(view), None),
            deadline: None,
            held: false,
            acts: false,
            scoping: false,
            keys: Vec::new(),
            tabs: false,
            places: false,
            folds: Vec::new(),
            status: None,
            status_at: None,
            reading: None,
            steps: Vec::new(),
            sample: None,
        }
    }

    /// Whether the list takes `key`, which the screen takes for itself otherwise: the tree's
    /// Ctrl+T and Ctrl+O choose its filters.
    pub(super) fn takes(&self, key: &Key) -> bool {
        matches!(self.shape, Shape::Tree(..))
            && TREE_FILTERS.iter().any(|&(binding, _)| key.is(binding))
    }

    /// The label of the tree's `entry` (`Picker::tree`).
    pub(super) fn tree_label(&self, entry: usize) -> Option<&str> {
        match &self.shape {
            Shape::Tree(view, _) => view.label(entry),
            _ => None,
        }
    }

    /// Shows `label` on the tree's `entry` (`Some(None)`: none; `None` leaves it as it was), and
    /// says `status` in place of the keys' hint until the next key, when given (`true`: a
    /// warning).
    pub(super) fn relabel(
        &mut self,
        entry: usize,
        label: Option<Option<Label>>,
        status: Option<(String, bool)>,
    ) {
        if let Shape::Tree(view, last) = &mut self.shape {
            if let Some(label) = label {
                let selected = view.rows().get(self.list.selected).map(|&(entry, _)| entry);
                view.set_label(entry, label);
                reselect(view, &mut self.list, last, selected.or(*last));
            }
            self.say(status);
        }
    }

    /// Says `hint` on the keys after the title, and under the rows the selected one's note.
    pub(super) fn noting(mut self, keys: String, row_notes: Vec<String>) -> Self {
        if let Shape::Rows { hint, notes, .. } = &mut self.shape {
            (*hint, *notes) = (keys, row_notes);
        }
        self
    }

    /// Makes the rows `headings` marks headings of the rows under them, which the selection
    /// passes over.
    pub(super) fn headed(mut self, headings: Vec<bool>) -> Self {
        self.list.headings = headings;
        self.list.settle(false);
        self
    }

    /// Keeps the list shown once answered, so that a session showing another in its place at
    /// once (`/settings`) does not show the prompt between them.
    pub(super) fn held(mut self) -> Self {
        self.held = true;
        self
    }

    pub(super) fn is_held(&self) -> bool {
        self.held
    }

    /// Shows the theme editor's sample session after `opening`'s banner in the conversation's
    /// place while the list is open, for the appearance chosen in it to show in context.
    pub(super) fn sampling(mut self, opening: Opening) -> Self {
        self.sample = Some(Box::new(opening));
        self
    }

    pub(super) fn sample(&self) -> Option<&Opening> {
        self.sample.as_deref()
    }

    /// Gives the list the keys of Scramjet's session selector: Ctrl+R ends it to rename the
    /// selected row; Ctrl+D asks to confirm, and Enter then ends it to delete the row, unless it
    /// is the current one; Ctrl+S, Ctrl+N and Ctrl+P end it to show its rows another way
    /// (`Toggle`). It shows even with no rows, which those keys can bring back.
    pub(super) fn acting(mut self) -> Self {
        self.acts = true;
        self
    }

    /// Makes `/scoped-models`' keys end the list with what they ask for on the selected row, as
    /// in Scramjet's list (`Act`); without a row they do nothing.
    pub(super) fn scoping(mut self) -> Self {
        self.scoping = true;
        self
    }

    /// Makes each of `keys`' bindings end the list with its action on the selected row.
    pub(super) fn keyed(mut self, keys: Vec<(Binding, Act)>) -> Self {
        self.keys = keys;
        self
    }

    /// Makes Left and Right end the list on the rows `steps` marks, with the selected row's value
    /// to step back (`Act::Back`) or forward (`Act::Forward`), also while a query is typed.
    pub(super) fn stepping(mut self, steps: Vec<bool>) -> Self {
        self.steps = steps;
        self
    }

    /// Makes Tab end the list where it is, for the session to show the other of two sets of
    /// rows, as Tab switches between all models and the scope in Scramjet's model selector.
    pub(super) fn tabbing(mut self) -> Self {
        self.tabs = true;
        self
    }

    /// Makes Enter end the list with where it was, its query and selection, for the session to
    /// show it there again (`at`).
    pub(super) fn placing(mut self) -> Self {
        self.places = true;
        self
    }

    /// Makes the rows `folds` marks open and close (`Act::Fold`).
    pub(super) fn folding(mut self, folds: Vec<Fold>) -> Self {
        self.folds = folds;
        self
    }

    /// Keeps the rows a query matches in their order, rather than best first; with headings, each
    /// under its heading, the best selected.
    pub(super) fn in_order(mut self) -> Self {
        if let Some(search) = &mut self.list.search {
            search.ordered = true;
        }
        self
    }

    /// Makes a query show the rows whose texts contain each of its words, rather than its
    /// characters in order, for texts as long as `/settings`' descriptions.
    pub(super) fn by_words(mut self) -> Self {
        if let Some(search) = &mut self.list.search {
            search.words = true;
        }
        self
    }

    /// Selects `row`, when it is shown.
    pub(super) fn on_row(mut self, row: usize) -> Self {
        if let Some(position) = self.list.rows.iter().position(|&shown| shown == row) {
            self.list.selected = position;
        }
        self
    }

    /// Shows the rows without a query after `prefixes`, the tree lines of Scramjet's threaded
    /// session list, `row` giving each one's text in the width left, as for `select`.
    pub(super) fn threaded(
        mut self,
        prefixes: Vec<String>,
        row: impl Fn(usize, usize) -> String,
    ) -> Self {
        let width = row_width();
        if let Shape::Rows {
            current, threaded, ..
        } = &mut self.shape
        {
            *threaded = (prefixes.iter().enumerate())
                .map(|(index, prefix)| {
                    let mark = if *current == Some(index) { 2 } else { 0 };
                    row(index, width.saturating_sub(prefix.width() + mark).max(1))
                })
                .collect();
        }
        self.list.tree = prefixes;
        self
    }

    /// Shows the rows `query` matches, as if typed.
    pub(super) fn query(mut self, query: String) -> Self {
        if let Some(search) = &mut self.list.search {
            search.query = query;
            self.list.filter();
        }
        self
    }

    /// Shows the list at `spot`, as one of its own keys left it, saying `status` in place of the
    /// keys' hint until the next key (`true`: a warning).
    pub(super) fn at(mut self, spot: Spot, status: Option<(String, bool)>) -> Self {
        if let Some(search) = &mut self.list.search {
            search.query = spot.query;
            self.list.filter();
        }
        let last = self.list.rows.len().saturating_sub(1);
        self.list.selected = spot.position.min(last);
        self.list.settle(true);
        self.say(status);
        self
    }

    /// Says `status` in place of the keys' hint, from now.
    fn say(&mut self, status: Option<(String, bool)>) {
        self.status = status;
        self.status_at = Some(Instant::now());
    }

    /// When the status shown goes by itself, if it does.
    fn status_ends(&self) -> Option<Instant> {
        let (_, warning) = self.status.as_ref().filter(|_| self.acts)?;
        Some(self.status_at? + STATUS_SHOWN[usize::from(*warning)])
    }

    /// The status shown in place of the keys' hint, if one is and has not gone.
    fn status(&self) -> Option<&(String, bool)> {
        match self.status_ends() {
            Some(end) if Instant::now() >= end => None,
            _ => self.status.as_ref(),
        }
    }

    /// Chooses the recommended option of a question after `wait`, unless `stop` is called first,
    /// and says so under the options, as Scramjet's next-step selector counts down.
    pub(super) fn counting_down(mut self, wait: Duration) -> Self {
        if let Shape::Question {
            recommended: Some(_),
            ..
        } = self.shape
        {
            self.deadline = Some(Instant::now() + wait);
        }
        self
    }

    /// Shows a next step's model and effort under a question's options, Left/Right and Shift+Tab
    /// choosing them.
    pub(super) fn routing(mut self, chosen: Route) -> Self {
        if let Shape::Question { route, .. } = &mut self.shape {
            *route = Some(chosen);
        }
        self
    }

    /// The model and effort chosen in a next step's list, and whether `row` starts a fresh
    /// session.
    pub(super) fn routed(&self, row: usize) -> Option<Routed> {
        match &self.shape {
            Shape::Question {
                route: Some(route), ..
            } => Some(route.routed(row)),
            _ => None,
        }
    }

    /// Ends the list once `done` is set, more rows having been read meanwhile, unless a
    /// deletion waits to be confirmed.
    pub(super) fn reading(mut self, done: Arc<AtomicBool>) -> Self {
        self.reading = Some(done);
        self
    }

    /// Where the list is, once the rows it waits for (`reading`) are read.
    pub(super) fn read(&self) -> Option<Spot> {
        let done = self.reading.as_ref()?.load(Ordering::Acquire);
        (done && !self.list.warned).then(|| self.spot())
    }

    /// Stops the countdown, as any key or click in Scramjet's selector does.
    pub(super) fn stop(&mut self) {
        self.deadline = None;
    }

    /// The option the countdown chose, once it has ended.
    pub(super) fn expired(&self) -> Option<usize> {
        let ended = self
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline);
        match &self.shape {
            Shape::Question { recommended, .. } if ended => *recommended,
            _ => None,
        }
    }

    /// How long until the countdown shows another second or ends, if it runs.
    pub(super) fn next_change(&self) -> Option<Duration> {
        let now = Instant::now();
        let status = (self.status_ends()).filter(|&end| end > now);
        let status = status.map(|end| end - now + Duration::from_millis(1));
        let status = match self.reading {
            Some(_) => Some(status.map_or(READ_CHECK, |status| status.min(READ_CHECK))),
            None => status,
        };
        let Some(deadline) = self.deadline else {
            return status;
        };
        let left = deadline.saturating_duration_since(now);
        let within = (left.as_nanos() % 1_000_000_000) as u64;
        let wait = match within {
            0 => Duration::from_secs(1).min(left),
            within => Duration::from_nanos(within),
        };
        // A poll's milliseconds would otherwise wake it just before.
        let wait = wait + Duration::from_millis(1);
        Some(status.map_or(wait, |status| status.min(wait)))
    }

    fn rows(
        title: &str,
        list: List,
        current: Option<usize>,
        row: impl Fn(usize, usize) -> String,
    ) -> Self {
        let width = row_width();
        let rows = (0..list.rows.len())
            .map(|index| row(index, width - if current == Some(index) { 2 } else { 0 }))
            .collect();
        Self {
            list,
            shape: Shape::Rows {
                title: title.to_owned(),
                hint: hint("select", &[], "cancel"),
                current,
                rows,
                notes: Vec::new(),
                threaded: Vec::new(),
            },
            deadline: None,
            held: false,
            acts: false,
            scoping: false,
            keys: Vec::new(),
            tabs: false,
            places: false,
            folds: Vec::new(),
            status: None,
            status_at: None,
            reading: None,
            steps: Vec::new(),
            sample: None,
        }
    }

    /// Whether there is nothing to choose from, whatever the query: the screen then returns
    /// nothing at once.
    pub(super) fn is_empty(&self) -> bool {
        if self.acts {
            return false;
        }
        match &self.list.search {
            Some(search) => search.texts.is_empty(),
            None => self.list.rows.is_empty(),
        }
    }

    /// Moves the selection, edits the query or asks to confirm a deletion, or returns what the
    /// key ended the list with.
    pub(super) fn key(&mut self, key: &Key) -> Option<Picked> {
        self.status = None;
        if let Shape::Tree(view, last) = &mut self.shape {
            return tree_key(view, &mut self.list, last, key);
        }
        let row = self.list.rows.get(self.list.selected).copied();
        if self.list.warned {
            if key.is(Binding::SelectConfirm) {
                self.list.warned = false;
                return Some(self.act(Act::Delete, row?));
            }
            if key.is(Binding::SelectCancel) {
                self.list.warned = false;
            }
            return None;
        }
        if let Shape::Question {
            route: Some(route), ..
        } = &mut self.shape
            && route.key(key, row.unwrap_or(0))
        {
            return route.edit.then_some(Picked::Row(row));
        }
        if let Shape::Question {
            options,
            field: Some(field),
            ..
        } = &mut self.shape
            && row == Some(options.len() - 1)
            && let Some(picked) = field_key(field, key)
        {
            return picked;
        }
        let scoped = [
            (Binding::SelectConfirm, Act::Toggle),
            (Binding::ModelsEnableAll, Act::EnableAll),
            (Binding::ModelsClearAll, Act::ClearAll),
            (Binding::ModelsToggleProvider, Act::Provider),
            (Binding::ModelsReorderUp, Act::Earlier),
            (Binding::ModelsReorderDown, Act::Later),
            (Binding::ModelsSave, Act::Save),
        ];
        if self.scoping
            && let Some(&(_, act)) = scoped.iter().find(|&&(binding, _)| key.is(binding))
        {
            return row.map(|row| self.act(act, row));
        }
        if let Some(&(_, act)) = self.keys.iter().find(|&&(binding, _)| key.is(binding)) {
            return row.map(|row| self.act(act, row));
        }
        if let Some(row) = row.filter(|&row| self.steps.get(row) == Some(&true)) {
            if key.is(Binding::CursorLeft) {
                return Some(self.act(Act::Back, row));
            }
            if key.is(Binding::CursorRight) {
                return Some(self.act(Act::Forward, row));
            }
        }
        let toggles = [
            (Binding::SessionToggleSort, Toggle::Sort),
            (Binding::SessionToggleNamedFilter, Toggle::Named),
            (Binding::SessionTogglePath, Toggle::Paths),
            (Binding::SessionToggleChains, Toggle::Chains),
        ];
        let fold = row.and_then(|row| Some((row, *self.folds.get(row)?)));
        let typed = (self.list.search.as_ref()).is_some_and(|search| !search.query.is_empty());
        let folded = match fold {
            Some((row, Fold::Closed)) if !typed && key.is(Binding::CursorRight) => Some(row),
            Some((row, Fold::Open)) if !typed && key.is(Binding::CursorLeft) => Some(row),
            Some((_, Fold::In(head))) if !typed && key.is(Binding::CursorLeft) => Some(head),
            Some((row, Fold::Closed | Fold::Open)) if key.is(Binding::SelectConfirm) => Some(row),
            _ => None,
        };
        if let Some(row) = folded {
            return Some(self.act(Act::Fold, row));
        }
        match key {
            _ if self.tabs && key.is(Binding::Tab) => return Some(Picked::Tab(self.spot())),
            _ if self.acts && key.is(Binding::SessionRename) => {
                return row.map(|row| self.act(Act::Rename, row));
            }
            _ if self.acts
                && let Some(&(_, toggle)) =
                    toggles.iter().find(|&&(binding, _)| key.is(binding)) =>
            {
                return Some(Picked::Toggle(toggle, self.spot()));
            }
            _ if self.acts
                && (key.is(Binding::SessionDelete)
                    || key.is(Binding::SessionDeleteNoninvasive)
                        && (self.list.search.as_ref())
                            .is_none_or(|search| search.query.is_empty())) =>
            {
                let current = match &self.shape {
                    Shape::Rows { current, .. } => *current,
                    Shape::Question { .. } | Shape::Tree(..) => None,
                };
                if row.is_some() && row == current {
                    let why = "Cannot delete the currently active session";
                    self.say(Some((why.to_owned(), true)));
                } else {
                    self.list.warned = row.is_some();
                }
                return None;
            }
            _ => {}
        }
        match self.list.key(key) {
            Some(Some(row)) if self.places => Some(Picked::Placed(row, self.spot())),
            picked => picked.map(Picked::Row),
        }
    }

    fn act(&self, act: Act, row: usize) -> Picked {
        Picked::Act(act, row, self.spot())
    }

    fn spot(&self) -> Spot {
        let query =
            (self.list.search.as_ref()).map_or_else(String::new, |search| search.query.clone());
        let (position, shown) = (self.list.selected, self.list.rows.clone());
        Spot {
            query,
            position,
            shown,
        }
    }

    /// The list's lines for a screen of `(width, height)`.
    pub(super) fn lines(&self, size: (usize, usize)) -> Vec<String> {
        match &self.shape {
            Shape::Rows {
                title,
                hint,
                current,
                rows,
                notes,
                threaded,
            } => {
                let (width, height) = size;
                let note =
                    (self.list.rows.get(self.list.selected)).and_then(|&index| notes.get(index));
                let mut under = Vec::new();
                if let Some(note) = note {
                    under.push(String::new());
                    let note_width = width.saturating_sub(1).max(8) - 2;
                    for row in wrapped(note, note_width, NOTE_ROWS) {
                        under.push(format!("  {}{row}{}", style::MUTED, style::RESET));
                    }
                }
                let room = (width, height.saturating_sub(under.len()));
                let rows = match self.list.filtered || threaded.is_empty() {
                    true => rows,
                    false => threaded,
                };
                let confirm;
                let header = match self.status() {
                    _ if self.list.warned => {
                        confirm = confirm_delete();
                        (title.as_str(), confirm.as_str(), style::SELECTOR_WARNING)
                    }
                    Some((status, true)) => {
                        (title.as_str(), status.as_str(), style::SELECTOR_WARNING)
                    }
                    Some((status, false)) => {
                        (title.as_str(), status.as_str(), style::SELECTOR_DONE)
                    }
                    None => (title.as_str(), hint.as_str(), style::MUTED),
                };
                let search = (self.list.search.as_ref())
                    .map(|search| (search.query.as_str(), search.none.as_str()));
                let row = |index: usize, width| text::clip(&rows[index], width);
                // As in Scramjet, of the lists with rows only the session list paints its
                // selected row.
                let band = self.acts.then_some(Band::Selected);
                let marks = (*current, band);
                let mut shown = lines(header, &self.list, search, None, marks, room, &row);
                shown.extend(under);
                shown
            }
            Shape::Tree(view, _) => {
                let tree_hint = tree_hint();
                let header = match self.status() {
                    Some((status, true)) => {
                        ("Session Tree", status.as_str(), style::SELECTOR_WARNING)
                    }
                    Some((status, false)) => {
                        ("Session Tree", status.as_str(), style::SELECTOR_DONE)
                    }
                    None => ("Session Tree", tree_hint.as_str(), style::MUTED),
                };
                let search = Some((view.query(), "No entries found"));
                let rows = view.rows();
                let row = |index: usize, width| text::clip(&rows[index].1, width);
                // As in Scramjet, the position shows with the filter, every row shown or not.
                let status = view.status();
                let marks = (None, Some(Band::Selected));
                lines(header, &self.list, search, Some(&status), marks, size, &row)
            }
            Shape::Question {
                title,
                options,
                recommended,
                route,
                field,
                note,
            } => {
                let selected = self.list.rows[self.list.selected];
                let mut tail =
                    (route.as_ref()).map_or_else(Vec::new, |route| route.lines(selected));
                tail.extend(note.iter().cloned());
                let typing = field.as_ref().filter(|field| field.open);
                let keys = match typing {
                    Some(_) => hint("send", &[], "cancel"),
                    None => hint("select", &[], "cancel"),
                };
                let hint = match self.deadline {
                    Some(deadline) => {
                        let left = deadline.saturating_duration_since(Instant::now());
                        let seconds = left.as_secs_f64().ceil() as u64;
                        // Shorter than Scramjet's `auto-selects recommendation in 3s`, so that
                        // the seconds show on a narrow terminal.
                        format!("{keys} · auto-selects in {seconds}s")
                    }
                    None => keys,
                };
                tail.push(hint);
                let question = (title.as_str(), options.as_slice(), *recommended);
                let fresh = |row| route.as_ref().is_some_and(|route| route.is_fresh(row));
                let field = field
                    .as_ref()
                    .map(|field| (field.text.as_str(), field.open));
                question_lines(question, &tail, &self.list, size, &fresh, field)
            }
        }
    }
}

/// What `key` does on a question's last row (`Picker::typing`): Enter opens its field, and once
/// open sends what is typed; typing opens it too, and edits it; Escape cancels the question.
/// `None`: the list's own keys take it, as Up and Down, which leave the field as it is.
fn field_key(field: &mut Field, key: &Key) -> Option<Option<Picked>> {
    match key {
        Key::Text(text) | Key::Paste(text) => {
            let text = text
                .chars()
                .map(|ch| if ch.is_whitespace() { ' ' } else { ch });
            field.text.extend(text.filter(|ch| !ch.is_control()));
            field.open = true;
        }
        _ if !field.open && key.is(Binding::SelectConfirm) => field.open = true,
        _ if !field.open => return None,
        _ if key.is(Binding::SelectConfirm) => {
            let typed = field.text.trim();
            return Some((!typed.is_empty()).then(|| Picked::Typed(typed.to_owned())));
        }
        _ if key.is(Binding::DeleteCharBackward) => drop(field.text.pop()),
        _ if key.is(Binding::DeleteWordBackward) => {
            let kept = (field.text.trim_end()).trim_end_matches(|c: char| !c.is_whitespace());
            field.text.truncate(kept.len());
        }
        _ if key.is(Binding::SelectUp) || key.is(Binding::SelectDown) => {
            field.open = false;
            return None;
        }
        _ if key.is(Binding::SelectCancel) => return Some(Some(Picked::Row(None))),
        _ => {}
    }
    Some(None)
}

/// What a key does in Scramjet's tree selector: typing searches, Ctrl+D, Ctrl+T, Ctrl+U, Ctrl+L
/// and Ctrl+A choose a filter and Tab or Ctrl+O cycles through them, Ctrl+Left and Ctrl+Right (or Alt)
/// fold or jump between branches, Left and Right page, Shift+L asks to label the entry, Shift+S
/// and Shift+P go back with a summary, Shift+T shows when labels were given, and Escape clears
/// the query before it cancels.
fn tree_key(
    view: &mut View,
    list: &mut List,
    last: &mut Option<usize>,
    key: &Key,
) -> Option<Picked> {
    let shown = view.rows().get(list.selected).map(|&(entry, _)| entry);
    let selected = shown.or(*last);
    let mut query = view.query().to_owned();
    let filter = TREE_FILTERS.iter().find(|&&(binding, _)| key.is(binding));
    match key {
        // As in Scramjet, where Shift+L and Shift+T are these keys, not text.
        _ if key.is(Binding::TreeEditLabel) => return shown.map(Picked::Label),
        _ if key.is(Binding::TreeSummarize) => return shown.map(|e| Picked::Summarize(e, false)),
        _ if key.is(Binding::TreeSummarizeWithPrompt) => {
            return shown.map(|entry| Picked::Summarize(entry, true));
        }
        _ if key.is(Binding::TreeToggleLabelTimestamp) => view.toggle_times(),
        Key::Text(text) | Key::Paste(text) => {
            let text = text
                .chars()
                .map(|ch| if ch.is_whitespace() { ' ' } else { ch });
            query.extend(text.filter(|ch| !ch.is_control()));
            view.set_query(query);
        }
        _ if key.is(Binding::DeleteCharBackward) => {
            query.pop()?;
            view.set_query(query);
        }
        _ if !query.is_empty() && key.is(Binding::SelectCancel) => view.set_query(String::new()),
        _ if let Some(&(_, filter)) = filter => match filter {
            Some(filter) => view.toggle(filter),
            None => view.cycle(key.is(Binding::TreeFilterCycleForward)),
        },
        _ if key.is(Binding::TreeFoldOrUp) || key.is(Binding::TreeUnfoldOrDown) => {
            let row = match key.is(Binding::TreeFoldOrUp) {
                true => view.fold_or_up(list.selected),
                false => view.unfold_or_down(list.selected),
            };
            *list = List::new(view.rows().len(), row, list.visible);
            return None;
        }
        // As in Scramjet, Left and Right page.
        _ if key.is(Binding::CursorLeft) => {
            return list.page(true).map(|_| Picked::Row(None));
        }
        _ if key.is(Binding::CursorRight) => {
            return list.page(false).map(|_| Picked::Row(None));
        }
        _ if key.is(Binding::SelectConfirm) => return shown.map(|entry| Picked::Row(Some(entry))),
        _ if key.is(Binding::SelectCancel) => return Some(Picked::Row(None)),
        _ => return list.key(key).map(|_| Picked::Row(None)),
    }
    reselect(view, list, last, selected);
    None
}

/// Selects `selected` among the rows `view` shows now, or its nearest shown ancestor, keeping it
/// as the entry selected last while none is shown, as Scramjet's tree does.
fn reselect(view: &View, list: &mut List, last: &mut Option<usize>, selected: Option<usize>) {
    *list = List::new(view.rows().len(), view.row_of(selected), list.visible);
    *last = (view.rows().get(list.selected).map(|&(entry, _)| entry)).or(selected);
}

struct List {
    /// The rows shown, in order: all of them, or those that match the query.
    rows: Vec<usize>,
    /// The selected row's position in `rows`.
    selected: usize,
    /// Rows shown at once, and moved by a page.
    visible: usize,
    search: Option<Box<Search>>,
    /// Whether each row is a heading, which cannot be selected; empty when none is.
    headings: Vec<bool>,
    /// The tree lines before each row without a query (`Picker::threaded`); empty when none.
    tree: Vec<String>,
    /// Whether a query chose the rows shown.
    filtered: bool,
    /// The selected row is about to be removed, and shows so.
    warned: bool,
}

struct Search {
    query: String,
    texts: Vec<Haystack>,
    /// Shown when no row matches.
    none: String,
    /// The selection without a query.
    initial: usize,
    /// Whether the rows a query matches keep their order (`Picker::in_order`).
    ordered: bool,
    /// Whether a query's words match as substrings (`Picker::by_words`).
    words: bool,
}

impl List {
    fn new(count: usize, initial: usize, visible: usize) -> Self {
        Self {
            rows: (0..count).collect(),
            selected: initial.min(count.saturating_sub(1)),
            visible,
            search: None,
            headings: Vec::new(),
            tree: Vec::new(),
            filtered: false,
            warned: false,
        }
    }

    fn is_heading(&self, position: usize) -> bool {
        (self.headings.get(self.rows[position])).is_some_and(|&heading| heading)
    }

    /// Moves the selection off a heading: up, or down to the first row under it.
    fn settle(&mut self, up: bool) {
        let count = self.rows.len();
        for _ in 0..count {
            if !self.is_heading(self.selected) {
                return;
            }
            self.selected = match up {
                true => (self.selected + count - 1) % count,
                false => (self.selected + 1) % count,
            };
        }
    }

    fn searching(texts: Vec<Haystack>, initial: usize, visible: usize, none: &str) -> Self {
        let mut list = Self::new(texts.len(), initial, visible);
        list.search = Some(Box::new(Search {
            query: String::new(),
            texts,
            none: none.into(),
            initial: list.selected,
            ordered: false,
            words: false,
        }));
        list
    }

    /// Moves the selection or edits the query, or returns what was chosen: `Some(None)` when
    /// cancelled.
    fn key(&mut self, key: &Key) -> Option<Option<usize>> {
        if let Some(search) = &mut self.search {
            let edited = match key {
                Key::Text(text) | Key::Paste(text) => {
                    let text = text
                        .chars()
                        .map(|ch| if ch.is_whitespace() { ' ' } else { ch });
                    search.query.extend(text.filter(|ch| !ch.is_control()));
                    true
                }
                _ if key.is(Binding::DeleteCharBackward) => search.query.pop().is_some(),
                _ if key.is(Binding::DeleteWordBackward) => {
                    let kept = search
                        .query
                        .trim_end()
                        .trim_end_matches(|c: char| !c.is_whitespace());
                    let cut = kept.len() < search.query.len();
                    search.query.truncate(kept.len());
                    cut
                }
                _ => false,
            };
            if edited {
                self.filter();
                return None;
            }
        }
        let Some(last) = self.rows.len().checked_sub(1) else {
            return key.is(Binding::SelectCancel).then_some(None);
        };
        let up = key.is(Binding::SelectUp);
        self.selected = match key {
            _ if up && self.selected == 0 => last,
            _ if up => self.selected - 1,
            _ if key.is(Binding::SelectDown) && self.selected == last => 0,
            _ if key.is(Binding::SelectDown) => self.selected + 1,
            _ if key.is(Binding::SelectPageUp) => return self.page(true),
            _ if key.is(Binding::SelectPageDown) => return self.page(false),
            _ if key.is(Binding::SelectFirst) => 0,
            _ if key.is(Binding::SelectLast) => last,
            _ if key.is(Binding::SelectConfirm) => return Some(Some(self.rows[self.selected])),
            _ if key.is(Binding::SelectCancel) => return Some(None),
            _ => self.selected,
        };
        self.settle(up);
        None
    }

    /// Moves the selection a page up, or down.
    fn page(&mut self, up: bool) -> Option<Option<usize>> {
        let last = self.rows.len().checked_sub(1)?;
        self.selected = match up {
            true => self.selected.saturating_sub(self.visible),
            false => (self.selected + self.visible).min(last),
        };
        self.settle(false);
        None
    }

    /// Shows the rows that match the query, the best one selected, or all rows without one.
    fn filter(&mut self) {
        let Some(search) = &self.search else {
            return;
        };
        let tokens = match search.words {
            true => fuzzy::words(&search.query),
            false => fuzzy::parse(&search.query),
        };
        self.filtered = !tokens.is_empty();
        if tokens.is_empty() {
            self.rows = (0..search.texts.len()).collect();
            self.selected = search.initial;
        } else if search.ordered && !self.headings.is_empty() {
            let heading = |row: usize| self.headings.get(row) == Some(&true);
            let best: Vec<usize> = (fuzzy::filter(&tokens, &search.texts).into_iter())
                .filter(|&row| !heading(row))
                .collect();
            let mut matched = best.clone();
            matched.sort_unstable();
            let mut rows = Vec::new();
            for row in matched {
                let above = (0..row).rev().find(|&above| heading(above));
                if let Some(above) = above.filter(|above| !rows.contains(above)) {
                    rows.push(above);
                }
                rows.push(row);
            }
            let first = best.first();
            self.selected =
                (first.and_then(|best| rows.iter().position(|row| row == best))).unwrap_or(0);
            self.rows = rows;
        } else {
            self.rows = fuzzy::filter(&tokens, &search.texts);
            if search.ordered {
                self.rows.sort_unstable();
            }
            self.selected = 0;
        }
        if !self.rows.is_empty() {
            self.settle(false);
        }
    }
}

/// The hint's lines beside and under `title` in `width` columns, at most `most`: what does not
/// fit beside it goes on under it, broken between its parts, as Scramjet's session selector
/// shows its keys on two lines.
fn header_lines(title: &str, hint: &str, width: usize, most: usize) -> Vec<String> {
    const SEPARATOR: &str = " · ";
    let beside = width.saturating_sub(title.width() + 2);
    let under = width.saturating_sub(2);
    let mut lines = vec![String::new()];
    for part in hint.split(SEPARATOR) {
        let (room, more) = (
            if lines.len() == 1 { beside } else { under },
            lines.len() < most,
        );
        let line = lines.last_mut().expect("one line at least");
        let wanted = line.width() + SEPARATOR.width() + part.width();
        if line.is_empty() {
            line.push_str(part);
        } else if wanted > room && more {
            lines.push(part.to_owned());
        } else {
            line.push_str(SEPARATOR);
            line.push_str(part);
        }
    }
    (lines.iter().enumerate())
        .map(|(at, line)| text::clip(line, if at == 0 { beside } else { under }))
        .collect()
}

/// The selector's lines for a terminal of `(width, height)`: the title with the hint in its
/// style, the `query` being typed (with no row matching it, `none`), the rows around the selected
/// one, the `current` row marked and the selected one on the `band`, if any, and, when some are
/// not shown or there is a `filter` to name after it, the selected row's position.
fn lines(
    (title, hint, hint_style): (&str, &str, Style),
    list: &List,
    search: Option<(&str, &str)>,
    filter: Option<&str>,
    (current, band): (Option<usize>, Option<Band>),
    (width, height): (usize, usize),
    row: &dyn Fn(usize, usize) -> String,
) -> Vec<String> {
    use style::{CURRENT, MUTED, RESET, SEARCH_CURSOR, SELECTED, SELECTOR_HEADING};
    use style::{SELECTOR_MARK, SELECTOR_TITLE, SELECTOR_TREE, SELECTOR_WARNING};
    // The last column stays empty, so that a full row does not move the cursor to the next.
    let width = width.saturating_sub(1).max(8);
    let shown = list.rows.len();
    let search_rows = usize::from(search.is_some());
    let wanted = list.visible.min(shown);
    // The keys' second line takes rows from the list while the selected row stays, their third
    // while those beside it stay too.
    let lines_for = height.saturating_sub(2 + search_rows);
    let most = 1
        + usize::from(lines_for >= 2 + wanted.min(1))
        + usize::from(lines_for >= HINT_LINES + wanted.min(3));
    let header = header_lines(title, hint, width, most);
    let room = (list.visible)
        .min(height.saturating_sub(2 + header.len() + search_rows))
        .max(1);
    let (window, all) = window(list, room);
    let mut lines = vec![];
    for (at, part) in header.iter().enumerate() {
        lines.push(match at {
            0 => format!("{SELECTOR_TITLE}{title}{RESET}  {hint_style}{part}{RESET}"),
            _ => format!("  {hint_style}{part}{RESET}"),
        });
    }
    if let Some((query, none)) = search {
        let query = tail(query, width - 3);
        lines.push(format!("> {query}{SEARCH_CURSOR} {RESET}"));
        if shown == 0 {
            let none = text::clip(none, width - 2);
            lines.push(format!("  {MUTED}{none}{RESET}"));
        }
    }
    for position in window {
        let Some(position) = position else {
            lines.push(String::new());
            continue;
        };
        let index = list.rows[position];
        let is_current = current == Some(index);
        let tree = match list.filtered {
            false => list.tree.get(index).map_or("", String::as_str),
            true => "",
        };
        let room = width - 2 - if is_current { 2 } else { 0 };
        let text = row(index, room.saturating_sub(tree.width()).max(1));
        let tree = match tree {
            "" => String::new(),
            tree => format!("{SELECTOR_TREE}{tree}{RESET}"),
        };
        let mark = if is_current {
            format!(" {CURRENT}✓{RESET}")
        } else {
            String::new()
        };
        let selected = if list.warned {
            SELECTOR_WARNING
        } else {
            SELECTED
        };
        lines.push(if list.is_heading(position) {
            format!("  {SELECTOR_HEADING}{text}{RESET}")
        } else if position == list.selected {
            // A styled row's resets would end the selection's style.
            let text = text.replace(RESET, &format!("{RESET}{selected}"));
            let band = band.map(Band::mark).map(String::from).unwrap_or_default();
            format!("{band}{SELECTOR_MARK}›{RESET} {tree}{selected}{text}{RESET}{mark}")
        } else {
            format!("  {tree}{text}{mark}")
        });
    }
    // Of the rows that can be selected.
    let rows = |end| (0..end).filter(|&at| !list.is_heading(at)).count();
    let at = if shown > 0 {
        rows(list.selected + 1)
    } else {
        0
    };
    if !all || filter.is_some() {
        lines.push(format!(
            "  {MUTED}({at}/{}){}{RESET}",
            rows(shown),
            filter.unwrap_or("")
        ));
    }
    lines
}

/// The positions of the rows to show in `room` lines around the selected one, `None` for the
/// blank line above a heading, and whether all are shown. As in Scramjet, the selected row stays
/// in the middle where it can. Rows scrolled away from their heading show it above them, and
/// a heading shows only with a row under it.
fn window(list: &List, room: usize) -> (Vec<Option<usize>>, bool) {
    let shown = list.rows.len();
    if shown == 0 {
        return (Vec::new(), true);
    }
    let above = |top: usize| match list.is_heading(top) {
        true => None,
        false => (0..top).rev().find(|&at| list.is_heading(at)),
    };
    let lines = |top: usize, end: usize| {
        let blanks = (top + 1..end).filter(|&at| list.is_heading(at)).count();
        usize::from(above(top).is_some()) + end - top + blanks
    };
    let selected = list.selected;
    let (mut top, mut end) = (selected, selected + 1);
    if lines(top, end) > room {
        return (vec![Some(selected)], shown == 1);
    }
    loop {
        let mut grew = false;
        if top > 0 && lines(top - 1, end) <= room {
            top -= 1;
            grew = true;
        }
        let next = end
            + if list.is_heading(end.min(shown - 1)) {
                2
            } else {
                1
            };
        if next <= shown && lines(top, next) <= room {
            end = next;
            grew = true;
        }
        if !grew {
            break;
        }
    }
    let mut window: Vec<_> = above(top).map(Some).into_iter().collect();
    for at in top..end {
        if at > top && list.is_heading(at) {
            window.push(None);
        }
        window.push(Some(at));
    }
    (window, top == 0 && end == shown)
}

/// A question's lines for a terminal of `(width, height)`: a rule, the title, the options around
/// the selected one, the selected one's position when some are not shown, the `tail` (the hint
/// on the keys last), a rule.
fn question_lines(
    (title, options, recommended): (&str, &[Choice], Option<usize>),
    tail: &[String],
    list: &List,
    (width, height): (usize, usize),
    fresh: &dyn Fn(usize) -> bool,
    field: Option<(&str, bool)>,
) -> Vec<String> {
    use style::{MUTED, QUESTION_BORDER, QUESTION_SELECTED, QUESTION_TITLE, RESET, SEARCH_CURSOR};
    let width = width.saturating_sub(1).max(8);
    let count = options.len();
    let selected = list.rows[list.selected];
    let rows: Vec<Vec<String>> = (0..count)
        .map(|index| {
            let option = &options[index];
            if let Some((typed, open)) = field.filter(|_| index == count - 1) {
                if open {
                    let typed = self::tail(typed, width.saturating_sub(3));
                    let row = format!("{QUESTION_SELECTED}→ {typed}{RESET}{SEARCH_CURSOR} {RESET}");
                    return vec![row];
                }
                if !typed.is_empty() {
                    let typed = Choice {
                        label: typed.to_owned(),
                        description: None,
                        value: String::new(),
                    };
                    return option_rows(&typed, index == selected, false, width);
                }
            }
            let marked;
            let option = match fresh(index) {
                true => {
                    let label = format!("{}{FRESH_MARK}", option.label);
                    marked = Choice {
                        label,
                        ..option.clone()
                    };
                    &marked
                }
                false => option,
            };
            option_rows(option, index == selected, recommended == Some(index), width)
        })
        .collect();
    // The rules, the title and the tail; the rest is for the options and their position.
    let room = height.saturating_sub(3 + tail.len()).max(1);
    let shown = list.visible.clamp(1, count);
    let mut top = selected.saturating_sub(shown / 2).min(count - shown);
    let mut end = top + shown;
    let needed = |top: usize, end: usize| {
        let position = usize::from(top > 0 || end < count);
        rows[top..end].iter().map(Vec::len).sum::<usize>() + position
    };
    // Options farthest from the selected one go first when they do not all fit.
    while end - top > 1 && needed(top, end) > room {
        if selected - top > end - 1 - selected {
            top += 1;
        } else {
            end -= 1;
        }
    }
    let rule = format!("{QUESTION_BORDER}{}{RESET}", "─".repeat(width));
    let title = text::clip(title, width);
    let mut lines = vec![rule.clone(), format!("{QUESTION_TITLE}{title}{RESET}")];
    let hidden = top > 0 || end < count;
    let option_room = room.saturating_sub(usize::from(hidden)).max(1);
    let options = rows[top..end].iter().flatten().take(option_room).cloned();
    lines.extend(options);
    if hidden {
        lines.push(format!("  {MUTED}({}/{count}){RESET}", selected + 1));
    }
    for line in tail {
        lines.push(format!("{MUTED}{}{RESET}", text::clip(line, width)));
    }
    lines.push(rule);
    lines
}

/// An option as Scramjet's question list shows it: `→` before the selected one, its label, then
/// its description indented under it, each wrapped to at most `OPTION_ROWS` rows.
fn option_rows(option: &Choice, selected: bool, recommended: bool, width: usize) -> Vec<String> {
    use style::{MUTED, NONE, QUESTION_SELECTED, RESET};
    let style = |text: String, other: Style| match (selected, other) {
        (true, _) => format!("{QUESTION_SELECTED}{text}{RESET}"),
        (false, NONE) => text,
        (false, other) => format!("{other}{text}{RESET}"),
    };
    let mark = if selected { "→ " } else { "  " };
    let mut rows: Vec<String> = wrapped(&option.label, width - 2, OPTION_ROWS)
        .into_iter()
        .enumerate()
        .map(|(row, text)| {
            style(
                format!("{}{text}", if row == 0 { mark } else { "  " }),
                NONE,
            )
        })
        .collect();
    if let Some(description) = &option.description {
        // As in Scramjet, only a recommended option's description says it is recommended.
        let text = match recommended {
            true => format!("[recommended] {description}"),
            false => description.clone(),
        };
        let width = width - DESCRIPTION_INDENT.len();
        for text in wrapped(&text, width, OPTION_ROWS) {
            rows.push(style(format!("{DESCRIPTION_INDENT}{text}"), MUTED));
        }
    }
    rows
}

/// `text` wrapped between words to `width` columns, in at most `most` rows, the last one ending
/// with `…` when there is more.
fn wrapped(text: &str, width: usize, most: usize) -> Vec<String> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let mut wrap = text::Wrap::new(width.max(1));
        let line = wrap.push(&text::printable(line)) + &wrap.finish();
        rows.extend(line.split('\n').map(str::to_owned));
    }
    if rows.len() > most {
        rows.truncate(most);
        let last = &mut rows[most - 1];
        *last = text::clip(&format!("{last}…"), width);
    }
    rows
}

/// The end of `text` that fits in `width` columns, so that the end of a long query or path shows.
pub(super) fn tail(text: &str, width: usize) -> &str {
    let mut used = 0;
    for (at, ch) in text.char_indices().rev() {
        used += ch.width().unwrap_or(0);
        if used > width {
            return &text[at + ch.len_utf8()..];
        }
    }
    text
}

#[cfg(test)]
mod tests;
