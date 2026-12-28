//! TQL → IR (SPEC §4.2).
//!
//! TQL is **SQLite expression syntax over a fixed vocabulary**. There is no
//! hand-rolled grammar here (D-14): a deterministic pre-pass rewrites the three
//! things that are not SQL (`@block`/`@page`, `[[x]]`/`#x`, `-- ` disabled
//! runs), and everything after that is [`sqlparser`] with `SQLiteDialect`.
//!
//! **The vocabulary is a whitelist by construction.** Lowering is an exhaustive
//! match over the `Expr` shapes §4.2.3 names; every other shape — an unknown
//! identifier, an unknown function, an operator outside [`CmpOp`] — produces a
//! diagnostic and never a silently reinterpreted filter (I-22: query text is
//! hostile outside content). A pre-visit additionally rejects the four AST
//! shapes that must never reach lowering at all (subqueries, `EXISTS`,
//! `IN (SELECT …)`, placeholders), so their rejection message names what they
//! are rather than what position they appeared in.
//!
//! **The page selector.** `@page and name = 'Project'` (the printer's spelling
//! of `@page name = 'Project'`) selects one page as a row, so a page with no
//! blocks is selected; it is the "this page" term of an export definition
//! (`docs/contracts/export-definitions.md`). OG's `(page "x")` is a different
//! query: the page's blocks. Inside an export definition block a rename
//! rewrites the quoted name (`page_name_literals`,
//! `crate::export_definition`); in any other query block it stays, as in OG.

use std::cell::Cell;
use std::ops::{ControlFlow, Range};

use sqlparser::ast::{
    BinaryOperator, Expr, Function, FunctionArg, FunctionArgExpr, FunctionArguments, Spanned as _,
    UnaryOperator, Value as SqlValue, Visit, Visitor,
};
use sqlparser::parser::Parser;
use sqlparser::tokenizer::{Token, TokenWithSpan, Tokenizer, Whitespace};

mod boolean;
mod calls;
mod carried;
mod prepass;
pub(crate) use carried::{carried, parse_tql_macro};
pub(crate) use prepass::{capsule, take_anchor};
mod vocabulary;
use calls::*;
use prepass::*;
use vocabulary::*;

use crate::ir::{
    decode_raw_hex, encode_raw_hex, Anchor, Attr, CapsuleError, CmpOp, Diagnostic, DiagnosticKind,
    Filter, Quant, Query, Rel, Source, Span, Value, ValueType, ViewSettings,
};

/// SPEC §4.2.2 guard 3. Deep enough for any authored query, shallow enough that
/// a pathological nesting cannot exhaust the stack inside the parser.
const RECURSION_LIMIT: usize = 64;

/// The ONE TQL entry point: text → `Query`, against a registry snapshot.
///
/// The registry changes exactly one thing: an unknown identifier or function
/// names the nearest property keys the graph actually has (§4.2.2). Nothing is
/// ever rewritten — a suggestion is text. Pass `&()` where there is no
/// graph.
pub(crate) fn parse_tql(text: &str, registry: &dyn crate::IndexRead) -> (Query, ViewSettings) {
    parse_tql_with_options(text, String::new(), registry)
}

/// [`parse_tql`] carrying an opaque trailing options map the macro dispatch
/// already split off (§4.3.1, X4).
///
/// The pane never supplies one — pane text is filter/anchor only and an
/// appended map there is a diagnostic, not a silent option edit — so this exists
/// for the `macro_tql` input, where the map is part of the persisted bytes and
/// must survive verbatim into `Source::Tql.og_options`.
pub(crate) fn parse_tql_with_options(
    text: &str,
    og_options: String,
    registry: &dyn crate::IndexRead,
) -> (Query, ViewSettings) {
    lower_tql(text, og_options, registry, None)
}

/// The page names an ACTIVE `name` comparison of `text` spells as a quoted
/// literal (`name = '…'`, `!=`, `in (…)`, `not in (…)`, and a block row's
/// `page.name`), as `(authored byte range, decoded name)` with the range
/// covering the quotes. Read by the same lowering that gives the comparison
/// its meaning, so a literal of any other field, a disabled `-- ` row and a
/// `[[x]]` the pre-pass spelled as a literal are never reported. The rename of
/// an export definition's page selector is the reader
/// (`crate::export_definition`). O(text).
pub fn page_name_literals(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let mut found = Vec::new();
    lower_tql(text, String::new(), &(), Some(&mut found));
    found
}

fn lower_tql(
    text: &str,
    og_options: String,
    registry: &dyn crate::IndexRead,
    name_literals: Option<&mut Vec<(Range<usize>, String)>>,
) -> (Query, ViewSettings) {
    let mut pre = pre_pass(text);
    let mut diagnostics = Vec::new();
    let read = match parse_expr_guarded(&pre.sql) {
        Ok((expr, tokens)) => match reject_forbidden_shapes(&expr) {
            Some(message) => Err(message.to_string()),
            None => Ok((expr, tokens)),
        },
        Err(message) => Err(message),
    };
    let filter = match &read {
        Ok((expr, tokens)) => {
            let scope = Scope::of(pre.anchor);
            Lower::new(
                text,
                &mut pre,
                tokens,
                registry,
                &mut diagnostics,
                name_literals,
            )
            .filter(expr, scope, 0..tokens.len())
        }
        // Refused as a whole: there is no condition to keep, only the text.
        Err(_) => Filter::False,
    };
    diagnostics.extend(pre.problems.drain(..).map(|(_, diagnostic)| diagnostic));
    if let Err(message) = read {
        diagnostics.push(Diagnostic::new(DiagnosticKind::Syntax, message));
    }
    let query = Query {
        anchor: pre.anchor,
        filter: if pre.empty { Filter::True } else { filter },
        diagnostics,
        source: Source::Tql {
            original: text.to_string(),
            og_options,
        },
    };
    (query, ViewSettings::default())
}

// ---------------------------------------------------------------------------
// 4.2.2 Guards
// ---------------------------------------------------------------------------

fn parse_expr_guarded(sql: &str) -> Result<(Expr, Vec<TokenWithSpan>), String> {
    let dialect = boolean::BooleanDialect;
    let tokens = Tokenizer::new(&dialect, sql)
        .tokenize_with_location()
        .map_err(|error| error.to_string())?;
    boolean::admit_tokens(&tokens)?;
    let mut parser = Parser::new(&dialect)
        .with_recursion_limit(RECURSION_LIMIT)
        .with_tokens_with_locations(tokens.clone());
    let expr = parser.parse_expr().map_err(|error| error.to_string())?;
    boolean::admit_ast(&expr)?;
    if parser.peek_token().token != Token::EOF {
        return Err(format!(
            "the query ends after a complete condition; `{}` is left over",
            parser.peek_token()
        ));
    }
    Ok((expr, tokens))
}

struct ForbiddenShapes;

impl Visitor for ForbiddenShapes {
    type Break = &'static str;

    fn pre_visit_expr(&mut self, expr: &Expr) -> ControlFlow<Self::Break> {
        let rejected = match expr {
            Expr::Subquery(_) => Some("a subquery is not part of the query language"),
            Expr::Exists { .. } => Some("`exists` is not part of the query language"),
            Expr::InSubquery { .. } => Some("`in (select …)` is not part of the query language"),
            Expr::Value(value) => matches!(
                value.value,
                SqlValue::Placeholder(_) | SqlValue::DollarQuotedString(_)
            )
            .then_some("a placeholder is not part of the query language"),
            _ => None,
        };
        match rejected {
            Some(message) => ControlFlow::Break(message),
            None => ControlFlow::Continue(()),
        }
    }
}

fn reject_forbidden_shapes(expr: &Expr) -> Option<&'static str> {
    match expr.visit(&mut ForbiddenShapes) {
        ControlFlow::Break(message) => Some(message),
        ControlFlow::Continue(()) => None,
    }
}

/// Whether a query with an error is refused as a whole, so it has no conditions to
/// change and only its `text` can be edited. One without a mistake that is refused
/// all the same is a text no macro can hold ([`carried`]).
pub(crate) fn refused_whole(text: &str) -> bool {
    if !crate::query_source_within_limit(text) {
        return true;
    }
    let (query, _) = parse_tql(text, &());
    !query.is_invalid() || query.filter == Filter::False
}

/// `text` read where a condition about `scope` stands, when it stands there by
/// itself: as one condition, to its last character.
pub(crate) fn read_condition(text: &str, scope: Scope) -> Option<Filter> {
    // A note to the end of the line would swallow the bracket.
    let text = format!("({text})");
    let mut pre = pre_pass(&text);
    let (expr, tokens) = parse_expr_guarded(&pre.sql).ok()?;
    let Expr::Nested(inner) = &expr else {
        return None;
    };
    let one = !matches!(
        **inner,
        Expr::Nested(_)
            | Expr::UnaryOp {
                op: UnaryOperator::Not,
                ..
            }
    ) && boolean::items(inner).is_none();
    if !one || reject_forbidden_shapes(&expr).is_some() {
        return None;
    }
    let mut diagnostics = Vec::new();
    let mut lower = Lower::new(&text, &mut pre, &tokens, &(), &mut diagnostics, None);
    Some(lower.filter(&expr, scope, 0..tokens.len()))
}

// ---------------------------------------------------------------------------
// 4.2.3 Vocabulary → IR
// ---------------------------------------------------------------------------

/// What a bare identifier binds to at this point in the expression. Inside a
/// relation predicate, identifiers bind to the ELEMENT, never to the outer row
/// (§3.2).
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Scope {
    Block,
    Page,
    /// The atom of one property key: the single identifier `value`.
    Atom,
    /// One reference of a block's `direct_refs` (OG `:block/refs`): its
    /// `name`, and the journal metadata OG derives for a referenced page
    /// (`journal`, `day`, graph-parser `page-name->map`). Exactly what
    /// `eval_direct_ref` answers, so no leaf here silently matches nothing.
    Ref,
}

impl Scope {
    pub(crate) fn of(anchor: Anchor) -> Scope {
        match anchor {
            Anchor::Block => Scope::Block,
            Anchor::Page => Scope::Page,
        }
    }

    /// What a condition on an element of `rel` is about.
    pub(crate) fn within(rel: Rel) -> Scope {
        match rel {
            Rel::Children | Rel::Parent | Rel::Ancestors | Rel::Descendants | Rel::Blocks => {
                Scope::Block
            }
            Rel::Page | Rel::Links | Rel::LinkedBy => Scope::Page,
            Rel::Props => Scope::Atom,
            Rel::Refs | Rel::DirectRefs | Rel::Tags => Scope::Ref,
        }
    }
}

/// The left-hand side of a comparison, resolved.
enum Target {
    Attr {
        through_page: bool,
        attr: Attr,
        ty: ValueType,
    },
    /// A property element of the block (or, with `through_page`, of its page).
    Prop { through_page: bool, key: String },
    /// The contextual `value` identifier inside a property-atom expression.
    Atom,
    /// A field of one reference inside `any(direct_refs, …)` ([`Scope::Ref`]).
    Ref { attr: Attr, ty: ValueType },
}

struct Lower<'a> {
    diagnostics: &'a mut Vec<Diagnostic>,
    /// The snapshot `UnknownIdent` suggestions are drawn from (§4.2.2, §6.2).
    /// Never consulted for anything else: the vocabulary is the whitelist in
    /// this file, not whatever keys a graph happens to hold.
    registry: &'a dyn crate::IndexRead,
    /// How many `off(…)` calls enclose the node being lowered. A diagnostic
    /// raised inside one is `disabled` — the row renders greyed with its
    /// message and does NOT invalidate the query (§3.5). Disabled state is
    /// DERIVED from the current tree, never stored on the node (§4.3.2).
    disabled_depth: usize,
    /// The text the author typed, which every [`Span`] counts in.
    original: &'a str,
    /// The tokens the PARSER read, white space and notes included. A stretch of
    /// the query is a range of them.
    tokens: &'a [TokenWithSpan],
    /// How many notes the conditions kept so far hold.
    kept_notes: usize,
    /// The places of `pre.sql`, which the tokens' places count in.
    places: Places,
    /// Where the last span ended ([`Span::counted_from`]).
    spanned: Cell<(usize, u32)>,
    origins: &'a [usize],
    /// [`PrePass::problems`] no condition has taken yet, in order of place.
    problems: &'a mut Problems,
    /// [`page_name_literals`]' collector; `None` for an ordinary parse.
    name_literals: Option<&'a mut Vec<(Range<usize>, String)>>,
}

impl<'a> Lower<'a> {
    fn new(
        original: &'a str,
        pre: &'a mut PrePass,
        tokens: &'a [TokenWithSpan],
        registry: &'a dyn crate::IndexRead,
        diagnostics: &'a mut Vec<Diagnostic>,
        name_literals: Option<&'a mut Vec<(Range<usize>, String)>>,
    ) -> Self {
        Lower {
            diagnostics,
            registry,
            disabled_depth: 0,
            original,
            tokens,
            kept_notes: 0,
            places: Places::of(&pre.sql),
            spanned: Cell::default(),
            origins: &pre.origins,
            problems: &mut pre.problems,
            name_literals,
        }
    }

    /// Record `operand` for [`page_name_literals`] when it is a quoted literal
    /// the author typed in an active row; the name in a `[[x]]` has no place of
    /// its own.
    fn note_name_literal(&mut self, operand: &Expr) {
        let operand = ref_argument(operand).unwrap_or(operand);
        if self.disabled_depth > 0 || self.name_literals.is_none() {
            return;
        }
        let Expr::Value(value) = operand else { return };
        let (SqlValue::SingleQuotedString(name) | SqlValue::DoubleQuotedString(name)) =
            &value.value
        else {
            return;
        };
        let Some((start, end)) = self.places.range(operand.span()) else {
            return;
        };
        let Some((&from, &to)) = self.origins.get(start).zip(self.origins.get(end)) else {
            return;
        };
        if from == to {
            return;
        }
        if let Some(found) = self.name_literals.as_deref_mut() {
            found.push((from..to, name.clone()));
        }
    }

    fn reject(&mut self, kind: DiagnosticKind, message: impl Into<String>) -> Filter {
        self.diagnose(Diagnostic::new(kind, message));
        Filter::False
    }

    /// Record a diagnostic, marking it `disabled` when it was raised inside an
    /// `off(…)` (§3.5). Every diagnostic this lowering produces goes through
    /// here, so the derivation has exactly one implementation.
    fn diagnose(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(Diagnostic {
            disabled: self.disabled_depth > 0,
            ..diagnostic
        });
    }

    /// `expr`, which the tokens `at` spell.
    fn filter(&mut self, expr: &Expr, scope: Scope, at: Range<usize>) -> Filter {
        if let Some((and, items, joins)) = boolean::items(expr) {
            let mut start = at.start;
            let mut read = Vec::with_capacity(items.len());
            for (n, item) in items.iter().enumerate() {
                let end = joins.get(n).map_or(at.end, |join| {
                    let place = join.span().start;
                    self.tokens
                        .partition_point(|token| token.span.start < place)
                });
                read.push(self.filter(item, scope, start..end));
                start = end + 1;
            }
            return if and {
                Filter::and(read)
            } else {
                Filter::or(read)
            };
        }
        // The brackets and the `not` are the first and last tokens but notes; a
        // note behind the condition of a `not` is that condition's.
        let inside = || {
            let is_note = |token: &TokenWithSpan| matches!(token.token, Token::Whitespace(_));
            self.trimmed(at.clone(), is_note)
        };
        match expr {
            Expr::Nested(inner) => {
                let at = inside();
                self.filter(inner, scope, at.start + 1..at.end - 1)
            }
            Expr::UnaryOp {
                op: UnaryOperator::Not,
                expr,
            } => Filter::not(self.filter(expr, scope, inside().start + 1..at.end)),
            // Everything else is ONE condition of the author's.
            leaf => self.leaf(leaf, scope, at),
        }
    }

    /// One condition. **A refused one is kept as it was typed** (§4.3.2), from
    /// the connector, bracket or comma before it to the one behind it, whatever
    /// refused it: it was refused when it left an error no condition inside it
    /// has taken for its own. One around a refused condition is kept with it when
    /// it holds a note elsewhere: what is read has no place for a note.
    fn leaf(&mut self, expr: &Expr, scope: Scope, at: Range<usize>) -> Filter {
        let first = self.diagnostics.len();
        let notes = self.kept_notes;
        let filter = self.condition(expr, scope, at.clone());
        let authored = self.authored(at.clone());
        let (original, spanned) = (self.original, &self.spanned);
        let span = Some(Span::counted_from(original, spanned, authored.clone()));
        // What the text itself does wrong. Then what the lowering made of it is
        // no news, but that the condition is about the other row is.
        let count = (self.problems).partition_point(|(place, _)| place.start < authored.end);
        let mut raised = self.diagnostics.split_off(first);
        if count > 0 {
            raised.retain(|d| d.span.is_some() || d.kind == DiagnosticKind::NotApplicable);
        }
        let mut refused = None;
        for diagnostic in raised.iter_mut().filter(|d| d.span.is_none()) {
            diagnostic.span = span;
            refused = refused.or(Some(diagnostic.kind));
        }
        self.diagnostics.append(&mut raised);
        for _ in 0..count {
            let (_, problem) = self.problems.pop_front().expect("counted");
            refused = refused.or(Some(problem.kind));
            self.diagnose(problem);
        }
        // An error of a switched-off condition inside does not refuse this one.
        let off = self.disabled_depth > 0;
        let inside = self.diagnostics[first..].iter().find(|d| d.disabled == off);
        let Some(kind) = refused.or(inside.map(|d| d.kind)) else {
            return filter;
        };
        let is_note = |token: &&TokenWithSpan| {
            use Whitespace::{MultiLineComment, SingleLineComment};
            matches!(
                &token.token,
                Token::Whitespace(SingleLineComment { .. } | MultiLineComment(_))
            )
        };
        let notes = notes + self.tokens[at].iter().filter(is_note).count();
        match filter {
            // A capsule holds what was typed.
            Filter::Raw { text, kind, .. } if notes == self.kept_notes => {
                Filter::Raw { text, kind, span }
            }
            filter if refused.is_none() && notes == self.kept_notes => filter,
            _ => {
                self.kept_notes = notes;
                Filter::Raw {
                    text: self.original[authored].to_string(),
                    kind,
                    span,
                }
            }
        }
    }

    /// `at` without the tokens at its ends that `skip` names.
    fn trimmed(&self, at: Range<usize>, skip: impl Fn(&TokenWithSpan) -> bool) -> Range<usize> {
        let tokens = &self.tokens[at.clone()];
        let from = tokens.iter().take_while(|token| skip(token)).count();
        let after = tokens[from..].iter().rev().take_while(|token| skip(token));
        at.start + from..at.end - after.count()
    }

    /// The bytes the author typed for the tokens `at`, without white space at
    /// the ends; a note there belongs to them.
    fn authored(&self, at: Range<usize>) -> Range<usize> {
        let at = self.trimmed(at, |token| {
            matches!(
                token.token,
                Token::Whitespace(Whitespace::Space | Whitespace::Newline | Whitespace::Tab)
            )
        });
        let origin = |token: usize| {
            let place = self.tokens.get(token).map(|token| token.span.start);
            let sql = place.and_then(|place| self.places.byte(place));
            self.origins[sql.unwrap_or(self.origins.len() - 1)]
        };
        let (from, to) = (origin(at.start), origin(at.end));
        // An open link takes the white space up to the next line with it.
        from..from + self.original[from..to].trim_end().len()
    }

    /// The tokens of each argument of the call that `at` spells.
    fn arguments(&self, at: Range<usize>) -> Vec<Range<usize>> {
        let (mut found, mut depth, mut start) = (Vec::new(), 0usize, at.start);
        for n in at {
            match self.tokens[n].token {
                Token::LParen | Token::LBracket | Token::LBrace => {
                    depth += 1;
                    if depth == 1 {
                        start = n + 1;
                    }
                }
                Token::RParen | Token::RBracket | Token::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        found.push(start..n);
                        break;
                    }
                }
                Token::Comma if depth == 1 => {
                    found.push(start..n);
                    start = n + 1;
                }
                _ => {}
            }
        }
        found
    }

    fn condition(&mut self, expr: &Expr, scope: Scope, at: Range<usize>) -> Filter {
        match expr {
            Expr::BinaryOp {
                left,
                op: binary,
                right,
            } => match binary {
                BinaryOperator::Regexp => self.regexp(left, right, scope),
                _ => match binary_cmp(binary) {
                    Some(op) => self.compare(left, op, right, scope),
                    None => self.reject(
                        DiagnosticKind::Syntax,
                        format!("`{binary}` is not a comparison the query language has"),
                    ),
                },
            },
            Expr::IsNull(inner) => self.presence(inner, CmpOp::IsNotSet, scope),
            Expr::IsNotNull(inner) => self.presence(inner, CmpOp::IsSet, scope),
            Expr::InList {
                expr,
                list,
                negated,
            } => self.in_list(expr, list, *negated, scope),
            Expr::Between {
                expr,
                negated,
                low,
                high,
            } => {
                let filter = self.between(expr, low, high, scope);
                if *negated {
                    Filter::not(filter)
                } else {
                    filter
                }
            }
            Expr::Like {
                negated,
                any: false,
                expr,
                pattern,
                escape_char,
            } => {
                let escape = match escape_char {
                    None => '\\',
                    Some(value) => match &value.value {
                        SqlValue::SingleQuotedString(text) if text.chars().count() == 1 => {
                            text.chars().next().unwrap_or('\\')
                        }
                        _ => {
                            return self.reject(
                                DiagnosticKind::Syntax,
                                "`escape` takes a one-character quoted string",
                            )
                        }
                    },
                };
                let filter = self.like(expr, pattern, escape, scope);
                if *negated {
                    Filter::not(filter)
                } else {
                    filter
                }
            }
            // Measured on sqlparser 0.62.0: plain `x regexp 'p'` arrives as
            // `BinaryOp { op: Regexp }` and only the NEGATED form arrives as
            // `RLike { regexp: true }`. The `RLIKE` alias is `regexp: false` and
            // is deliberately NOT admitted (§4.3.2): one spelling, one operator.
            Expr::RLike {
                negated,
                expr,
                pattern,
                regexp: true,
            } => {
                let filter = self.regexp(expr, pattern, scope);
                if *negated {
                    Filter::not(filter)
                } else {
                    filter
                }
            }
            Expr::Function(function) => self.function(function, scope, at),
            Expr::Value(value) => match &value.value {
                SqlValue::Boolean(true) => Filter::True,
                SqlValue::Boolean(false) => Filter::False,
                other => self.reject(
                    DiagnosticKind::Syntax,
                    format!("`{other}` is a value, not a condition"),
                ),
            },
            Expr::Identifier(ident) => self.reject_ident(
                &ident.value,
                format!("`{ident}` is not a condition on its own"),
            ),
            other => self.reject(
                DiagnosticKind::Syntax,
                format!("`{other}` is not part of the query language"),
            ),
        }
    }

    // -- comparisons --------------------------------------------------------

    fn compare(&mut self, left: &Expr, op: CmpOp, right: &Expr, scope: Scope) -> Filter {
        let Some(target) = self.target(left, scope) else {
            return Filter::False;
        };
        if matches!(
            target,
            Target::Attr {
                attr: Attr::Name,
                ..
            }
        ) && matches!(op, CmpOp::Eq | CmpOp::NotEq)
        {
            self.note_name_literal(right);
        }
        let ty = self.value_type(&target, right);
        let Some(value) = self.value(right, ty) else {
            return Filter::False;
        };
        // `prop('k') = ''` is the IsBlank spelling (§4.2.3): present, and no
        // atoms. It is a property form only — `content = ''` is an ordinary
        // equality against the empty string.
        if matches!(target, Target::Prop { .. }) && op == CmpOp::Eq && value == Value::text("") {
            return self.build(target, CmpOp::IsBlank, Value::None, ty);
        }
        self.build(target, op, value, ty)
    }

    fn presence(&mut self, inner: &Expr, op: CmpOp, scope: Scope) -> Filter {
        let Some(target) = self.target(inner, scope) else {
            return Filter::False;
        };
        let ty = match &target {
            Target::Attr { ty, .. } | Target::Ref { ty, .. } => *ty,
            _ => ValueType::Text,
        };
        self.build(target, op, Value::None, ty)
    }

    fn in_list(&mut self, left: &Expr, list: &[Expr], negated: bool, scope: Scope) -> Filter {
        let Some(target) = self.target(left, scope) else {
            return Filter::False;
        };
        if matches!(
            target,
            Target::Attr {
                attr: Attr::Name,
                ..
            }
        ) {
            for item in list {
                self.note_name_literal(item);
            }
        }
        let ty = list
            .first()
            .map(|first| self.value_type(&target, first))
            .unwrap_or(ValueType::Text);
        let mut items = Vec::with_capacity(list.len());
        for item in list {
            match self.value(item, ty) {
                Some(value) => items.push(value),
                None => return Filter::False,
            }
        }
        let op = if negated { CmpOp::NotIn } else { CmpOp::In };
        self.build(target, op, Value::List { items }, ty)
    }

    fn between(&mut self, left: &Expr, low: &Expr, high: &Expr, scope: Scope) -> Filter {
        let Some(target) = self.target(left, scope) else {
            return Filter::False;
        };
        let ty = self.value_type(&target, low);
        let (Some(low), Some(high)) = (self.value(low, ty), self.value(high, ty)) else {
            return Filter::False;
        };
        self.build(
            target,
            CmpOp::Between,
            Value::List {
                items: vec![low, high],
            },
            ty,
        )
    }

    /// `content regexp '<pattern>'` (§4.2.3, §4.3.2). Content-only, text pattern.
    ///
    /// This SERIALIZES an operation Tine already performs — the OG
    /// `(content-regex "…")` head — so the semantics are exactly today's
    /// `regex::Regex` over the block's ORIGINAL visible text, case and inline
    /// flags included. It is not a second regex engine and not an opening for
    /// arbitrary functions. `op_applies` refuses it on every other row and type
    /// in the §4.2.3 matrix.
    fn regexp(&mut self, left: &Expr, pattern: &Expr, scope: Scope) -> Filter {
        let Some(target) = self.target(left, scope) else {
            return Filter::False;
        };
        let Some(Value::Text { text }) = self.value(pattern, ValueType::Text) else {
            return self.reject(
                DiagnosticKind::Syntax,
                "a `regexp` pattern is a quoted string",
            );
        };
        self.build(target, CmpOp::Regex, Value::text(text), ValueType::Text)
    }

    /// The pattern is always text, but whether `like` applies is decided by the
    /// TARGET's type, as `presence` does: §4.2.3 refuses it on a date or
    /// checkbox attribute.
    fn like(&mut self, left: &Expr, pattern: &Expr, escape: char, scope: Scope) -> Filter {
        let Some(target) = self.target(left, scope) else {
            return Filter::False;
        };
        let ty = match &target {
            Target::Attr { ty, .. } | Target::Ref { ty, .. } => *ty,
            _ => ValueType::Text,
        };
        let Some(Value::Text { text }) = self.value(pattern, ValueType::Text) else {
            return self.reject(
                DiagnosticKind::Syntax,
                "a `like` pattern is a quoted string",
            );
        };
        // The IR's LIKE pattern always escapes with `\`; an `ESCAPE 'c'` clause
        // is re-encoded into that convention here, so the stored pattern means
        // what the author wrote and prints back without the clause.
        let text = crate::text::reencode_like_escape(&text, escape);
        match crate::text::LikePattern::compile(&text).starts_with_prefix() {
            Some(prefix) => self.build(target, CmpOp::StartsWith, Value::text(prefix), ty),
            None => self.build(target, CmpOp::Like, Value::text(text), ty),
        }
    }

    // -- leaf construction --------------------------------------------------

    fn build(&mut self, target: Target, op: CmpOp, value: Value, ty: ValueType) -> Filter {
        if !op_applies(&target, op, ty) {
            let what = match &target {
                Target::Attr { attr, .. } => format!("`{}`", attr_label(*attr)),
                Target::Ref { attr, .. } => format!("a reference's `{}`", attr_label(*attr)),
                Target::Prop { .. } | Target::Atom => format!("a {} property", ty.label()),
            };
            return self.reject(
                DiagnosticKind::Syntax,
                format!("`{}` does not apply to {what}", op_label(op)),
            );
        }
        match target {
            Target::Attr {
                through_page, attr, ..
            } => self.hop(through_page, Filter::attr(attr, op, value)),
            Target::Atom => Filter::attr(Attr::Value, op, value),
            Target::Ref { attr, .. } => Filter::attr(attr, op, value),
            Target::Prop { through_page, key } => {
                let key_test = Filter::attr(Attr::Key, CmpOp::Eq, Value::text(key));
                let leaf = match op {
                    CmpOp::IsSet => Filter::rel(Rel::Props, Quant::Any, key_test),
                    CmpOp::IsNotSet => Filter::rel(Rel::Props, Quant::None, key_test),
                    CmpOp::IsBlank => Filter::rel(
                        Rel::Props,
                        Quant::Any,
                        Filter::and(vec![
                            key_test,
                            Filter::attr(Attr::AtomCount, CmpOp::Eq, Value::Number { number: 0.0 }),
                        ]),
                    ),
                    CmpOp::Eq
                    | CmpOp::NotEq
                    | CmpOp::Lt
                    | CmpOp::Le
                    | CmpOp::Gt
                    | CmpOp::Ge
                    | CmpOp::Between
                    | CmpOp::In
                    | CmpOp::NotIn
                    | CmpOp::Like
                    | CmpOp::StartsWith
                    | CmpOp::Match
                    | CmpOp::Regex => Filter::rel(
                        Rel::Props,
                        Quant::Any,
                        Filter::and(vec![key_test, Filter::attr(Attr::Value, op, value)]),
                    ),
                };
                self.hop(through_page, leaf)
            }
        }
    }

    /// `through_page` means an actual hop from the CURRENT block row. It is
    /// resolved while the target is read, rather than from the query's outer
    /// anchor: inside `@page and any(blocks, ...)` the current row is a block.
    fn hop(&mut self, through_page: bool, filter: Filter) -> Filter {
        if through_page {
            Filter::rel(Rel::Page, Quant::Any, filter)
        } else {
            filter
        }
    }

    // -- identifiers --------------------------------------------------------

    fn target(&mut self, expr: &Expr, scope: Scope) -> Option<Target> {
        match expr {
            Expr::Nested(inner) => self.target(inner, scope),
            Expr::Identifier(ident) => {
                let name = ident.value.to_ascii_lowercase();
                let resolved = match scope {
                    Scope::Atom => (name == "value").then_some(Target::Atom),
                    Scope::Ref => {
                        let resolved = ref_attr(&name).map(|(attr, ty)| Target::Ref { attr, ty });
                        if resolved.is_none() {
                            self.not_a_ref_field(&ident.value);
                        }
                        return resolved;
                    }
                    Scope::Block => block_attr(&name).map(|(attr, ty)| Target::Attr {
                        through_page: false,
                        attr,
                        ty,
                    }),
                    Scope::Page => page_attr(&name).map(|(attr, ty)| Target::Attr {
                        through_page: false,
                        attr,
                        ty,
                    }),
                };
                if resolved.is_none() && !self.wrong_row_ident(&name, scope) {
                    self.unknown_ident(&ident.value);
                }
                resolved
            }
            Expr::CompoundIdentifier(parts) => {
                let spelled = parts
                    .iter()
                    .map(|part| part.value.to_ascii_lowercase())
                    .collect::<Vec<_>>();
                if scope == Scope::Ref {
                    self.not_a_ref_field(&spelled.join("."));
                    return None;
                }
                if scope == Scope::Block && spelled.len() == 2 && spelled[0] == "page" {
                    if let Some((attr, ty)) = page_attr(&spelled[1]) {
                        return Some(Target::Attr {
                            through_page: true,
                            attr,
                            ty,
                        });
                    }
                }
                self.unknown_ident(&spelled.join("."));
                None
            }
            Expr::Function(function) => {
                let name = function_name(function);
                if let Some(message) = function_modifier(function, &name)
                    .or_else(|| non_positional_argument(function, &name))
                {
                    self.reject(DiagnosticKind::Syntax, message);
                    return None;
                }
                let args = function_args(function);
                if scope == Scope::Ref {
                    self.not_a_ref_field(&format!("{name}(…)"));
                    return None;
                }
                match (name.as_str(), args.len()) {
                    ("prop", 1) => self.string_arg(args[0]).map(|key| Target::Prop {
                        through_page: false,
                        key: tine_base::property_key::fold_property_key(&key),
                    }),
                    ("page_prop", 1) => self.string_arg(args[0]).map(|key| Target::Prop {
                        through_page: scope == Scope::Block,
                        key: tine_base::property_key::fold_property_key(&key),
                    }),
                    _ => {
                        self.reject_ident(
                            &name,
                            format!("`{name}` is not something the query language compares"),
                        );
                        None
                    }
                }
            }
            other => {
                self.reject(
                    DiagnosticKind::Syntax,
                    format!("`{other}` is not something the query language compares"),
                );
                None
            }
        }
    }

    /// **The anchor mismatch, §3.5's own diagnostic source (§7.4).**
    ///
    /// `task` at `@page` is not an unknown name: it is a perfectly good block
    /// field asked of a page row. Saying "is not a field of this query" sends
    /// the author looking for a typo, and collapsing the leaf to `False`
    /// throws away the condition they wrote — which is exactly what an anchor
    /// switch must not do, because switching back has to bring it home.
    ///
    /// Returns whether the name belongs to the OTHER row, and says so.
    fn wrong_row_ident(&mut self, name: &str, scope: Scope) -> bool {
        let suggestions = match scope {
            // A page field asked of a block row has an honest spelling that
            // works: the explicit hop.
            Scope::Block if page_attr(name).is_some() => vec![format!("page.{name}")],
            Scope::Page if block_attr(name).is_some() => Vec::new(),
            _ => return false,
        };
        self.not_applicable(name, scope, suggestions);
        true
    }

    fn not_applicable(&mut self, name: &str, scope: Scope, suggestions: Vec<String>) -> Filter {
        let row = match scope {
            Scope::Page => "pages",
            _ => "blocks",
        };
        let message = format!("`{name}` does not apply to {row}");
        self.diagnose(Diagnostic {
            suggestions,
            ..Diagnostic::new(DiagnosticKind::NotApplicable, message)
        });
        Filter::False
    }

    /// SPEC §4.2.2 guard 2. Suggestions are the registry's nearest keys —
    /// property keys the graph actually has, written as the `prop('…')` call
    /// that would have worked. Nothing is rewritten silently.
    fn unknown_ident(&mut self, name: &str) {
        let diagnostic = Diagnostic::new(
            DiagnosticKind::UnknownIdent,
            format!("`{name}` is not a field of this query"),
        );
        self.diagnose(self.suggested(diagnostic, name));
    }

    /// An identifier inside `any(direct_refs, …)` that a reference does not
    /// have. Not a property-key typo, so no registry suggestions.
    fn not_a_ref_field(&mut self, name: &str) {
        self.diagnose(Diagnostic::new(
            DiagnosticKind::UnknownIdent,
            format!("`{name}` is not a field of a reference; a reference has `name`, `journal` and `day`"),
        ));
    }

    /// Attach the registry's nearest keys to a diagnostic that named an
    /// identifier the vocabulary does not have.
    fn suggested(&self, mut diagnostic: Diagnostic, name: &str) -> Diagnostic {
        diagnostic.suggestions = self.registry.suggestions(name);
        diagnostic
    }

    /// `reject` for the identifier-shaped rejections, which carry suggestions.
    fn reject_ident(&mut self, name: &str, message: impl Into<String>) -> Filter {
        let diagnostic = Diagnostic::new(DiagnosticKind::UnknownIdent, message);
        self.diagnose(self.suggested(diagnostic, name));
        Filter::False
    }

    // -- values -------------------------------------------------------------

    /// The compared type: an attribute's fixed type, or — for a property atom —
    /// the type the literal spells. This types the IR's *value*, not the atom:
    /// the atom is coerced at evaluation by its key's effective type (§6.3), so
    /// the same printed query answers correctly under either.
    fn value_type(&mut self, target: &Target, operand: &Expr) -> ValueType {
        match target {
            Target::Attr { ty, .. } | Target::Ref { ty, .. } => *ty,
            Target::Prop { .. } | Target::Atom => literal_type(operand),
        }
    }

    /// A date literal; an out-of-range relative offset is a diagnostic, never
    /// a garbage day (the [`DateToken`](crate::DateToken) grammar).
    fn date(&mut self, text: &str) -> Option<Value> {
        if crate::RelativeDate::parse(text) == Some(crate::RelativeDate::OutOfRange) {
            self.reject(
                DiagnosticKind::Syntax,
                format!(
                    "date offset `{text}` is out of range (at most {} years)",
                    crate::MAX_DATE_OFFSET_YEARS
                ),
            );
            return None;
        }
        Some(Value::date(text))
    }

    fn value(&mut self, expr: &Expr, ty: ValueType) -> Option<Value> {
        if let Some(text) = text_operand(expr) {
            return if ty == ValueType::Date {
                self.date(text)
            } else {
                Some(Value::text(text))
            };
        }
        match expr {
            Expr::Nested(inner) => self.value(inner, ty),
            Expr::Identifier(ident) if ident.value.eq_ignore_ascii_case("today") => {
                Some(Value::date("today"))
            }
            Expr::UnaryOp {
                op: UnaryOperator::Minus,
                expr,
            } => match self.value(expr, ty)? {
                Value::Number { number } => Some(Value::Number { number: -number }),
                other => {
                    self.reject(
                        DiagnosticKind::Syntax,
                        format!("`-` does not apply to {other:?}"),
                    );
                    None
                }
            },
            Expr::Value(value) => match &value.value {
                SqlValue::Number(text, _) => {
                    if ty == ValueType::Date {
                        return self.date(text);
                    }
                    match text.parse::<f64>() {
                        Ok(number) => Some(Value::Number { number }),
                        Err(_) => {
                            self.reject(
                                DiagnosticKind::Syntax,
                                format!("`{text}` is not a number"),
                            );
                            None
                        }
                    }
                }
                SqlValue::Boolean(value) => Some(Value::Bool { value: *value }),
                other => {
                    self.reject(
                        DiagnosticKind::Syntax,
                        format!("`{other}` is not a value the query language compares against"),
                    );
                    None
                }
            },
            other => {
                self.reject(
                    DiagnosticKind::Syntax,
                    format!("`{other}` is not a value the query language compares against"),
                );
                None
            }
        }
    }

    fn string_arg(&mut self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Value(value) => match &value.value {
                SqlValue::SingleQuotedString(text) | SqlValue::DoubleQuotedString(text) => {
                    Some(text.clone())
                }
                other => {
                    self.reject(
                        DiagnosticKind::Syntax,
                        format!("`{other}` is not a quoted name"),
                    );
                    None
                }
            },
            other => {
                self.reject(
                    DiagnosticKind::Syntax,
                    format!("`{other}` is not a quoted name"),
                );
                None
            }
        }
    }

    // -- functions used as conditions ---------------------------------------

    /// The call `function`, which the tokens `at` spell.
    fn function(&mut self, function: &Function, scope: Scope, at: Range<usize>) -> Filter {
        let name = function_name(function);
        if let Some(message) = function_modifier(function, &name) {
            return self.reject(DiagnosticKind::Syntax, message);
        }
        // A reference has fields, not relations or page conditions: only the
        // `off(…)` wrapper and the capsule stand for a condition on one.
        if scope == Scope::Ref && !matches!(name.as_str(), "off" | "raw_hex") {
            return self.reject(
                DiagnosticKind::Syntax,
                format!("`{name}(…)` is not a condition on a reference; compare its `name`, `journal` or `day`"),
            );
        }
        if name == "near" {
            return self.near(function, scope, at);
        }
        if let Some(message) = non_positional_argument(function, &name) {
            return self.reject(DiagnosticKind::Syntax, message);
        }
        let args = function_args(function);
        match (name.as_str(), args.len()) {
            ("ref", 1) => match self.string_arg(args[0]) {
                Some(page) => Filter::page_ref(page),
                None => Filter::False,
            },
            ("direct_ref", 1) if scope == Scope::Block => match self.string_arg(args[0]) {
                Some(page) => Filter::rel(
                    Rel::DirectRefs,
                    Quant::Any,
                    Filter::attr(Attr::Name, CmpOp::Eq, Value::text(page)),
                ),
                None => Filter::False,
            },
            ("tag", 1) if scope == Scope::Block => match self.string_arg(args[0]) {
                Some(tag) => Filter::rel(
                    Rel::Tags,
                    Quant::Any,
                    Filter::attr(Attr::Name, CmpOp::Eq, Value::text(tag)),
                ),
                None => Filter::False,
            },
            ("page_tag", 1) | ("tag", 1) => match self.string_arg(args[0]) {
                Some(tag) => {
                    let leaf = Filter::rel(
                        Rel::Props,
                        Quant::Any,
                        Filter::and(vec![
                            Filter::attr(Attr::Key, CmpOp::Eq, Value::text("tags")),
                            Filter::attr(Attr::Value, CmpOp::Eq, Value::text(tag)),
                        ]),
                    );
                    self.hop(scope == Scope::Block, leaf)
                }
                None => Filter::False,
            },
            ("off", 1) => {
                self.disabled_depth += 1;
                let inner = self.filter(args[0], scope, self.arguments(at)[0].clone());
                self.disabled_depth -= 1;
                Filter::off(inner)
            }
            ("raw_hex", 2) => self.raw_hex(args[0], args[1]),
            ("any", 2) => self.quantified(Quant::Any, args[0], args[1], scope, at),
            ("every", 2) => self.quantified(Quant::Every, args[0], args[1], scope, at),
            ("none", 2) => self.quantified(Quant::None, args[0], args[1], scope, at),
            _ => self.reject_ident(
                &name,
                format!("`{name}` is not a function of the query language"),
            ),
        }
    }

    /// `raw_hex('<kind>', '<hex>')` — the preservation capsule (§4.3.2, R4).
    ///
    /// Literal arguments only, decoded strictly, and **never evaluated or
    /// reparsed**: the result is a `Raw` node carrying the exact original
    /// payload and the kind that rejected it, plus that kind's diagnostic. A
    /// capsule that will not decode is a refused condition like any other.
    fn raw_hex(&mut self, kind_arg: &Expr, hex_arg: &Expr) -> Filter {
        let (Some(kind_name), Some(hex)) = (self.string_arg(kind_arg), self.string_arg(hex_arg))
        else {
            return Filter::False;
        };
        match decode_raw_hex(&kind_name, &hex) {
            Ok((kind, text)) => {
                self.diagnose(Diagnostic::new(kind, retained_message(kind, &text)));
                Filter::raw(text, kind)
            }
            Err(error) => {
                let why = match error {
                    CapsuleError::UnknownKind => "an unknown kind",
                    CapsuleError::NotHex => "invalid hexadecimal",
                    CapsuleError::NotUtf8 => "bytes that are not text",
                    CapsuleError::TooLarge => "more text than a query may hold",
                };
                self.reject(
                    DiagnosticKind::Syntax,
                    format!("this preserved condition carries {why} and cannot be read back"),
                )
            }
        }
    }

    /// `near(<seeds>, <k> [, '<dir>'])` (`docs/contracts/tql-links-near.md`).
    /// Positional arguments only; any other shape is a syntax diagnostic,
    /// never a silently different search. A fourth argument, and any named
    /// argument (the prototype's `through => …`), is reserved for hub control
    /// (D-20261018-T1) and refused with a message that says so.
    fn near(&mut self, function: &Function, scope: Scope, at: Range<usize>) -> Filter {
        match scope {
            Scope::Page => {}
            Scope::Block => {
                return self.not_applicable("near", scope, Vec::new());
            }
            Scope::Atom | Scope::Ref => {
                return self.reject(
                    DiagnosticKind::Syntax,
                    "`near` is a page condition, not a property value test",
                )
            }
        }
        const USAGE: &str =
            "`near` takes seeds, a number of steps, and an optional 'out', 'in' or 'both'";
        const RESERVED: &str = "`near` takes at most three arguments: seeds, a number of steps, and 'out', 'in' or 'both'; a fourth argument is reserved for a later version";
        let FunctionArguments::List(list) = &function.args else {
            return self.reject(DiagnosticKind::Syntax, USAGE);
        };
        if list.duplicate_treatment.is_some() || !list.clauses.is_empty() {
            return self.reject(DiagnosticKind::Syntax, USAGE);
        }
        if list.args.len() > 3
            || list.args.iter().any(|arg| {
                matches!(
                    arg,
                    FunctionArg::Named { .. } | FunctionArg::ExprNamed { .. }
                )
            })
        {
            return self.reject(DiagnosticKind::Syntax, RESERVED);
        }
        let mut positional = Vec::new();
        for arg in &list.args {
            match arg {
                FunctionArg::Unnamed(FunctionArgExpr::Expr(expr)) => positional.push(expr),
                _ => return self.reject(DiagnosticKind::Syntax, USAGE),
            }
        }
        if !(2..=3).contains(&positional.len()) {
            return self.reject(DiagnosticKind::Syntax, USAGE);
        }
        let k = match positional[1] {
            Expr::Value(value) => match &value.value {
                SqlValue::Number(text, _) => text.parse::<u32>().ok(),
                _ => None,
            },
            _ => None,
        };
        let Some(k) = k else {
            return self.reject(
                DiagnosticKind::Syntax,
                format!(
                    "`near` takes a whole number of steps, not `{}`",
                    positional[1]
                ),
            );
        };
        let dir = match positional.get(2) {
            None => crate::ir::NearDir::Both,
            Some(Expr::Value(value)) => match &value.value {
                SqlValue::SingleQuotedString(text) => {
                    match crate::ir::NearDir::from_tql_name(text) {
                        Some(dir) => dir,
                        None => {
                            return self.reject(
                                DiagnosticKind::Syntax,
                                format!("`near` goes 'out', 'in' or 'both', not '{text}'"),
                            )
                        }
                    }
                }
                _ => return self.reject(DiagnosticKind::Syntax, USAGE),
            },
            Some(_) => return self.reject(DiagnosticKind::Syntax, USAGE),
        };
        let seeds = self.filter(positional[0], Scope::Page, self.arguments(at)[0].clone());
        Filter::near(seeds, k, dir)
    }

    /// `quant(over, pred)`, which the tokens `at` spell.
    fn quantified(
        &mut self,
        quant: Quant,
        over: &Expr,
        pred: &Expr,
        scope: Scope,
        at: Range<usize>,
    ) -> Filter {
        let pred_at = self.arguments(at)[1].clone();
        // `every(prop('k'), value op v)`: the collection is the atoms of one key
        // and the predicate is the atom test, conjoined with the key equality
        // that scopes it (§3.3).
        if let Expr::Function(function) = over {
            let name = function_name(function);
            if let Some(message) = function_modifier(function, &name)
                .or_else(|| non_positional_argument(function, &name))
            {
                return self.reject(DiagnosticKind::Syntax, message);
            }
            let args = function_args(function);
            if matches!(name.as_str(), "prop" | "page_prop") && args.len() == 1 {
                let Some(key) = self.string_arg(args[0]) else {
                    return Filter::False;
                };
                let atom = self.filter(pred, Scope::Atom, pred_at);
                let leaf = Filter::rel(
                    Rel::Props,
                    quant,
                    Filter::and(vec![
                        Filter::attr(
                            Attr::Key,
                            CmpOp::Eq,
                            Value::text(tine_base::property_key::fold_property_key(&key)),
                        ),
                        atom,
                    ]),
                );
                return self.hop(name == "page_prop" && scope == Scope::Block, leaf);
            }
        }
        let Expr::Identifier(ident) = over else {
            return self.reject(
                DiagnosticKind::Syntax,
                "a quantifier ranges over a relation or a property",
            );
        };
        let rel = match (ident.value.to_ascii_lowercase().as_str(), scope) {
            ("children", Scope::Block) => Rel::Children,
            ("parent", Scope::Block) => Rel::Parent,
            ("ancestors", Scope::Block) => Rel::Ancestors,
            ("descendants", Scope::Block) => Rel::Descendants,
            // OG `:block/refs`, the references authored on this block. Its
            // element is one reference: `name`, `journal`, `day` (card BhkrU:
            // `any(direct_refs, day > today)` is "mentions a day after today").
            ("direct_refs", Scope::Block) => Rel::DirectRefs,
            ("blocks", Scope::Page) => Rel::Blocks,
            // The link table's two directions (docs/contracts/tql-links-near.md):
            // the element is a page row.
            ("links", Scope::Page) => Rel::Links,
            ("linked_by", Scope::Page) => Rel::LinkedBy,
            // The relation exists — on the other row (§7.4).
            (name @ ("children" | "parent" | "ancestors" | "descendants"), Scope::Page)
            | (name @ ("blocks" | "links" | "linked_by"), Scope::Block)
            | (name @ "direct_refs", Scope::Page) => {
                return self.not_applicable(name, scope, Vec::new());
            }
            (name, _) => {
                return self.reject_ident(name, format!("`{name}` is not a relation of this row"));
            }
        };
        Filter::rel(rel, quant, self.filter(pred, Scope::within(rel), pred_at))
    }
}

// ---------------------------------------------------------------------------
// Vocabulary tables
// ---------------------------------------------------------------------------

/// The prose a retained capsule shows. Diagnostic PROSE may be regenerated;
/// the payload and its kind may not be lost (§4.3.2). The renderer shows the
/// decoded original text, never the hexadecimal.
fn retained_message(kind: DiagnosticKind, text: &str) -> String {
    format!("`{text}` {}", retained_reason(kind))
}

fn retained_reason(kind: DiagnosticKind) -> &'static str {
    match kind {
        DiagnosticKind::UnknownHead => "is not a query filter",
        DiagnosticKind::UnknownIdent => "is not part of the query language",
        DiagnosticKind::NotApplicable => "does not apply to this row",
        DiagnosticKind::Depth => "is nested too deeply",
        DiagnosticKind::Size => "is too large",
        DiagnosticKind::Syntax => "does not parse",
    }
}

/// What a published page says of the errors that stop `query`. The message of a
/// TQL error is for the author and may quote the query, which the page's readers
/// were never shown, so they get the reason alone, whatever the message says.
pub fn published_messages(query: &Query, diagnostics: &[Diagnostic]) -> Vec<String> {
    let tql = matches!(query.source, Source::Tql { .. });
    (diagnostics.iter().filter(|d| !d.disabled))
        .map(|d| match tql {
            true => format!("A condition {}", retained_reason(d.kind)),
            false => d.message.clone(),
        })
        .collect()
}

/// Where each character and each line of a text begins, read once, so finding a
/// place does not count from the start of the text again.
struct Places {
    /// The byte every character begins at, and the end of the text.
    chars: Vec<usize>,
    /// The index in `chars` every line begins at.
    lines: Vec<usize>,
}

impl Places {
    fn of(text: &str) -> Self {
        let mut lines = vec![0];
        lines.extend((text.chars().enumerate()).filter_map(|(i, c)| (c == '\n').then_some(i + 1)));
        let chars = text.char_indices().map(|(at, _)| at);
        Places {
            chars: chars.chain([text.len()]).collect(),
            lines,
        }
    }

    /// A sqlparser `Location` (1-based line, 1-based CHARACTER column) as a
    /// byte offset. `None` for the empty location sqlparser uses when a node
    /// has no span.
    fn byte(&self, location: sqlparser::tokenizer::Location) -> Option<usize> {
        let line = self.lines.get(location.line.checked_sub(1)? as usize)?;
        let column = location.column.checked_sub(1)? as usize;
        self.chars.get(line + column).copied()
    }

    fn range(&self, span: sqlparser::tokenizer::Span) -> Option<(usize, usize)> {
        self.byte(span.start).zip(self.byte(span.end))
    }
}

#[cfg(test)]
#[path = "tql_tests.rs"]
mod tests;
